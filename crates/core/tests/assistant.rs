//! Assistant : « où est tel fichier », « quel fichier contient « … » », « où sont mes
//! applications ». Dossiers temporaires uniquement ; Claude est remplacé par un faux modèle.

use std::cell::RefCell;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use organizer_core::assistant::{
    Llm, NoSpotlight, Source, Spotlight, Toolbox, answer_locally, answer_with_claude,
    content_search,
};
use organizer_core::exec::{Place, Whereabout};
use organizer_core::forbidden::{ForbiddenRules, Platform, UserDirs};
use serde_json::{Value, json};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn sandbox() -> Result<(tempfile::TempDir, PathBuf), Box<dyn std::error::Error>> {
    let dir = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let root = dir.path().canonicalize()?;
    Ok((dir, root))
}

fn rules(home: &Path) -> Result<ForbiddenRules, Box<dyn std::error::Error>> {
    Ok(ForbiddenRules::new(
        Platform::current(),
        &UserDirs {
            home: home.to_string_lossy().into_owned(),
            app_data: None,
            local_app_data: None,
            system_root: None,
        },
    )?)
}

fn docx(path: &Path, paragraph: &str) -> TestResult {
    let mut zip = zip::ZipWriter::new(fs::File::create(path)?);
    zip.start_file(
        "word/document.xml",
        zip::write::SimpleFileOptions::default(),
    )?;
    write!(
        zip,
        "<w:document><w:body><w:p><w:r><w:t>{paragraph}</w:t></w:r></w:p></w:body></w:document>"
    )?;
    zip.finish()?;
    Ok(())
}

fn toolbox<'a>(
    root: &Path,
    rules: &'a ForbiddenRules,
    spotlight: &'a dyn Spotlight,
) -> Toolbox<'a> {
    Toolbox {
        root: Some(root.to_path_buf()),
        rules,
        history: Vec::new(),
        left: Vec::new(),
        spotlight,
        disks: Vec::new(),
    }
}

#[test]
fn the_file_that_contains_a_sentence_is_found_with_an_excerpt() -> TestResult {
    let (_dir, root) = sandbox()?;
    let rules = rules(&root)?;
    fs::create_dir_all(root.join("Notes"))?;
    fs::write(
        root.join("Notes/maison.txt"),
        "Chauffage révisé.\nLe code Wi-Fi de la box : chaton42\n",
    )?;
    fs::write(root.join("liste.txt"), "pain, lait")?;
    docx(
        &root.join("lettre.docx"),
        "Rendez-vous chez Tante Odile le 12 mars",
    )?;
    fs::write(root.join("faux.txt"), [0u8, 159, 146, 150])?;

    let found = content_search(&root, &rules, "code wi-fi", 10)?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].path, root.join("Notes/maison.txt"));
    assert!(found[0].detail.contains("chaton42"), "{}", found[0].detail);

    let found = content_search(&root, &rules, "tante odile", 10)?;
    assert_eq!(
        found.iter().map(|f| f.path.clone()).collect::<Vec<_>>(),
        vec![root.join("lettre.docx")]
    );
    Ok(())
}

#[test]
fn a_git_repository_is_never_read_by_the_assistant() -> TestResult {
    let (_dir, root) = sandbox()?;
    let rules = rules(&root)?;
    fs::create_dir_all(root.join("projet/.git"))?;
    fs::write(root.join("projet/secret.txt"), "code wifi chaton42")?;
    assert!(content_search(&root, &rules, "chaton42", 10)?.is_empty());
    Ok(())
}

#[cfg(target_os = "macos")]
#[test]
fn applications_are_listed_where_they_are_never_moved() -> TestResult {
    let (_dir, root) = sandbox()?;
    let rules = rules(&root)?;
    fs::create_dir_all(root.join("Calculette.app/Contents"))?;
    fs::write(root.join("Calculette.app/Contents/Info.plist"), "<plist/>")?;
    fs::write(root.join("note.txt"), "x")?;

    let answer = answer_locally(
        "Où sont mes applications ?",
        &toolbox(&root, &rules, &NoSpotlight),
    );
    assert_eq!(answer.findings.len(), 1);
    assert_eq!(answer.findings[0].path, root.join("Calculette.app"));
    assert!(answer.text.contains("ne déplace jamais"));
    Ok(())
}

#[test]
fn a_file_tidied_last_month_is_found_through_the_history() -> TestResult {
    let (_dir, root) = sandbox()?;
    let rules = rules(&root)?;
    fs::create_dir_all(root.join("Factures"))?;
    fs::write(root.join("Factures/Facture EDF mars.pdf"), "%PDF")?;
    let mut tools = toolbox(&root, &rules, &NoSpotlight);
    tools.root = None;
    tools.history = vec![Whereabout {
        original: root.join("Facture EDF mars.pdf"),
        place: Place::At(root.join("Factures/Facture EDF mars.pdf")),
        at_unix: 1_788_000_000,
        still_there: true,
    }];

    let answer = answer_locally("où est passée ma facture d'électricité ?", &tools);
    assert_eq!(answer.findings[0].source, Source::History);
    assert_eq!(
        answer.findings[0].path,
        root.join("Factures/Facture EDF mars.pdf")
    );
    assert!(
        answer.text.contains("rangé le 2026-08-29"),
        "{}",
        answer.text
    );
    Ok(())
}

/// Faux Claude : rejoue des réponses écrites d'avance et garde les requêtes reçues.
struct ScriptedClaude {
    replies: RefCell<Vec<Value>>,
    requests: RefCell<Vec<Value>>,
}

impl Llm for ScriptedClaude {
    fn messages(&self, body: &Value) -> Result<Value, String> {
        self.requests.borrow_mut().push(body.clone());
        let mut replies = self.replies.borrow_mut();
        if replies.is_empty() {
            return Err("plus de réponse".into());
        }
        Ok(replies.remove(0))
    }
}

#[test]
fn claude_uses_the_read_only_tools_then_answers_with_real_paths() -> TestResult {
    let (_dir, root) = sandbox()?;
    let rules = rules(&root)?;
    fs::write(root.join("maison.txt"), "Le code wifi : chaton42")?;
    let claude = ScriptedClaude {
        replies: RefCell::new(vec![
            json!({
                "stop_reason": "tool_use",
                "content": [
                    { "type": "text", "text": "Je cherche." },
                    { "type": "tool_use", "id": "t1", "name": "chercher_dans_le_contenu", "input": { "texte": "code wifi" } },
                    { "type": "tool_use", "id": "t2", "name": "supprimer_fichier", "input": { "chemin": "/" } }
                ]
            }),
            json!({
                "stop_reason": "end_turn",
                "content": [{ "type": "text", "text": "Le code wifi est dans maison.txt." }]
            }),
        ]),
        requests: RefCell::new(Vec::new()),
    };

    let answer = answer_with_claude(
        &claude,
        "claude-sonnet-5-5",
        "où est le code wifi ?",
        &toolbox(&root, &rules, &NoSpotlight),
    )?;

    assert_eq!(answer.text, "Le code wifi est dans maison.txt.");
    assert_eq!(answer.engine, "claude-sonnet-5-5");
    assert_eq!(answer.findings.len(), 1);
    assert_eq!(answer.findings[0].path, root.join("maison.txt"));
    // Deuxième requête : les résultats des outils, dont un refus pour l'outil inexistant.
    let requests = claude.requests.borrow();
    assert_eq!(requests.len(), 2);
    let tools: Vec<&str> = requests[0]["tools"]
        .as_array()
        .ok_or("tools")?
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert_eq!(
        tools,
        [
            "chercher_par_nom",
            "chercher_dans_le_contenu",
            "chercher_par_origine",
            "chercher_sur_mes_disques",
            "historique_des_rangements",
            "applications"
        ]
    );
    let results = &requests[1]["messages"][2]["content"];
    assert_eq!(results[0]["tool_use_id"], "t1");
    assert!(
        results[0]["content"]
            .as_str()
            .ok_or("contenu")?
            .contains("maison.txt")
    );
    assert_eq!(results[1]["is_error"], true);
    assert!(fs::read_to_string(root.join("maison.txt"))?.contains("chaton42"));
    Ok(())
}

#[test]
fn a_model_that_never_stops_calling_tools_is_cut_off() -> TestResult {
    let (_dir, root) = sandbox()?;
    let rules = rules(&root)?;
    let looping = json!({
        "stop_reason": "tool_use",
        "content": [{ "type": "tool_use", "id": "t", "name": "applications", "input": {} }]
    });
    let claude = ScriptedClaude {
        replies: RefCell::new(vec![looping; 10]),
        requests: RefCell::new(Vec::new()),
    };
    let result = answer_with_claude(&claude, "m", "?", &toolbox(&root, &rules, &NoSpotlight));
    assert!(result.is_err_and(|e| e.contains("trop d'étapes")));
    assert_eq!(claude.requests.borrow().len(), 6);
    Ok(())
}

/// Faux Spotlight : renvoie toujours les mêmes chemins.
struct FixedSpotlight(Vec<PathBuf>);

impl Spotlight for FixedSpotlight {
    fn by_name(&self, _: &str) -> Vec<PathBuf> {
        self.0.clone()
    }
    fn by_content(&self, _: &str) -> Vec<PathBuf> {
        self.0.clone()
    }
}

#[test]
fn spotlight_results_inside_a_git_repository_or_a_hidden_folder_are_dropped() -> TestResult {
    let (_dir, root) = sandbox()?;
    let rules = rules(&root)?;
    fs::create_dir_all(root.join("projet/.git"))?;
    fs::create_dir_all(root.join("projet/src"))?;
    fs::write(root.join("projet/src/demo.rs"), "code wifi")?;
    fs::create_dir_all(root.join(".cache"))?;
    fs::write(root.join(".cache/notes.txt"), "code wifi")?;
    fs::write(root.join("maison.txt"), "Code Wi-Fi : chaton42")?;
    let spotlight = FixedSpotlight(vec![
        root.join("projet/src/demo.rs"),
        root.join(".cache/notes.txt"),
        root.join("maison.txt"),
    ]);
    let mut tools = toolbox(&root, &rules, &spotlight);
    tools.root = None;
    let found = tools.find_by_content("code wifi");
    assert_eq!(
        found.iter().map(|f| f.path.clone()).collect::<Vec<_>>(),
        vec![root.join("maison.txt")]
    );
    assert_eq!(found[0].source, Source::Spotlight);
    Ok(())
}

#[test]
fn the_excerpt_of_a_sensitive_document_never_reaches_claude() -> TestResult {
    let (_dir, root) = sandbox()?;
    let rules = rules(&root)?;
    fs::write(
        root.join("rib.txt"),
        "Banque Exemple\nIBAN : FR76 3000 6000 0112 3456 7890 189",
    )?;
    let claude = ScriptedClaude {
        replies: RefCell::new(vec![
            json!({
                "stop_reason": "tool_use",
                "content": [{ "type": "tool_use", "id": "t1", "name": "chercher_dans_le_contenu", "input": { "texte": "Banque Exemple" } }]
            }),
            json!({ "stop_reason": "end_turn", "content": [{ "type": "text", "text": "C'est rib.txt." }] }),
        ]),
        requests: RefCell::new(Vec::new()),
    };
    let answer = answer_with_claude(
        &claude,
        "m",
        "où est mon RIB ?",
        &toolbox(&root, &rules, &NoSpotlight),
    )?;
    assert_eq!(answer.findings[0].path, root.join("rib.txt"));
    let sent = claude.requests.borrow()[1].to_string();
    // Ni extrait, ni nom : seul le nombre de documents sensibles part (pas d'oracle).
    assert!(!sent.contains("rib.txt"), "{sent}");
    assert!(
        !sent.contains("FR76") && !sent.contains("3000 6000"),
        "{sent}"
    );
    assert!(sent.contains("documents_sensibles_non_transmis"));
    Ok(())
}

/// Index factice : deux fichiers téléchargés, l'un depuis la CAF, l'autre depuis un dépôt git.
struct Origins(Vec<(PathBuf, String)>);

impl Spotlight for Origins {
    fn by_name(&self, _: &str) -> Vec<PathBuf> {
        Vec::new()
    }
    fn by_content(&self, _: &str) -> Vec<PathBuf> {
        Vec::new()
    }
    fn by_origin(&self, site: &str) -> Vec<(PathBuf, String)> {
        self.0
            .iter()
            .filter(|(_, url)| url.contains(site))
            .cloned()
            .collect()
    }
}

// « Le PDF téléchargé sur le site de la CAF » : le site d'où vient un fichier, noté par
// macOS au téléchargement, suffit à le retrouver ; une zone interdite reste exclue.
#[test]
fn a_file_is_found_by_the_site_it_was_downloaded_from() -> TestResult {
    use organizer_core::assistant::{Intent, understand};
    assert_eq!(
        understand("Où est le PDF téléchargé sur le site de la CAF le mois dernier ?"),
        Intent::Origin("caf".into())
    );
    assert_eq!(
        understand("les fichiers téléchargés depuis https://www.impots.gouv.fr"),
        Intent::Origin("impots.gouv.fr".into())
    );
    assert_eq!(
        understand("files downloaded from ameli.fr"),
        Intent::Origin("ameli.fr".into())
    );

    let (_dir, root) = sandbox()?;
    let rules = rules(&root)?;
    fs::create_dir_all(root.join("Downloads"))?;
    fs::create_dir_all(root.join("projet/.git"))?;
    fs::write(root.join("Downloads/attestation.pdf"), "x")?;
    fs::write(root.join("projet/attestation.pdf"), "x")?;
    let spotlight = Origins(vec![
        (
            root.join("Downloads/attestation.pdf"),
            "https://wwwd.caf.fr/attestation".into(),
        ),
        (
            root.join("projet/attestation.pdf"),
            "https://caf.fr/x".into(),
        ),
    ]);
    let tools = toolbox(&root, &rules, &spotlight);
    let answer = answer_locally("le pdf téléchargé sur le site de la caf", &tools);
    assert_eq!(answer.findings.len(), 1, "le dépôt git reste exclu");
    assert_eq!(
        answer.findings[0].path,
        root.join("Downloads/attestation.pdf")
    );
    assert!(answer.findings[0].detail.contains("wwwd.caf.fr"));
    assert!(answer.text.contains("1 fichier téléchargé depuis « caf »"));
    Ok(())
}

// « Sur quel disque est mon projet 2023 ? » : la réponse vient du catalogue du disque, même
// débranché ; branché, le chemin complet permet de le montrer.
#[test]
fn the_disk_holding_a_file_is_named_even_unplugged() -> TestResult {
    use organizer_core::assistant::{Intent, understand};
    use organizer_core::disks::{Catalog, Entry, KnownDisk};
    assert!(matches!(
        understand("Sur quel disque est mon projet 2023 ?"),
        Intent::OnDisk(_)
    ));
    assert!(matches!(
        understand("which drive has my holiday photos"),
        Intent::OnDisk(_)
    ));

    let (_dir, root) = sandbox()?;
    let rules = rules(&root)?;
    let archives = Catalog {
        name: "Archives".into(),
        uuid: "U-1".into(),
        at_unix: 1_792_972_800,
        complete: true,
        files: vec![
            Entry {
                path: "Projets/Projet 2023/rapport.pdf".into(),
                size: 10,
                modified: 0,
            },
            Entry {
                path: "Musique/album.mp3".into(),
                size: 10,
                modified: 0,
            },
        ],
    };
    let mut tools = toolbox(&root, &rules, &NoSpotlight);
    let answer = answer_locally("Sur quel disque est mon projet 2023 ?", &tools);
    assert!(
        answer.text.contains("Aucun disque n'est catalogué"),
        "{}",
        answer.text
    );

    tools.disks = vec![KnownDisk {
        catalog: archives.clone(),
        mount: None,
    }];
    let answer = answer_locally("Sur quel disque est mon projet 2023 ?", &tools);
    assert_eq!(answer.findings.len(), 1, "{answer:?}");
    assert_eq!(answer.findings[0].source, Source::Disk);
    assert!(
        answer
            .text
            .contains("« Archives », débranché (catalogué le 2026-10-26)"),
        "{}",
        answer.text
    );
    // Une question ordinaire cherche aussi sur les disques.
    let answer = answer_locally("où est mon projet 2023", &tools);
    assert!(answer.findings.iter().any(|f| f.source == Source::Disk));

    tools.disks = vec![KnownDisk {
        catalog: archives,
        mount: Some(PathBuf::from("/Volumes/Archives")),
    }];
    let found = tools.find_on_disks("projet 2023 disque");
    assert_eq!(
        found[0].path,
        PathBuf::from("/Volumes/Archives/Projets/Projet 2023/rapport.pdf")
    );
    assert!(found[0].detail.ends_with("branché"));
    Ok(())
}
