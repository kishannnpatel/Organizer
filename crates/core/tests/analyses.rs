//! Analyses en lecture seule sur le jeu de démo : dossiers oubliés, doublons, documents
//! sensibles (features/sensible.feature), espace disque, recherche (features/recherche.feature).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use organizer_core::analysis::{
    Sensitive, disk_usage, duplicates, forgotten_folders, search, sensitive_files,
};
use organizer_core::forbidden::{ForbiddenRules, Platform, RulesError, UserDirs};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn demo() -> Result<(tempfile::TempDir, PathBuf, ForbiddenRules), Box<dyn std::error::Error>> {
    let dir = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let root = dir.path().canonicalize()?;
    organizer_core::demo::generate(&root, 42)?;
    let rules = rules_for(&root)?;
    Ok((dir, root, rules))
}

fn rules_for(home: &Path) -> Result<ForbiddenRules, RulesError> {
    ForbiddenRules::new(
        Platform::current(),
        &UserDirs {
            home: home.to_string_lossy().into_owned(),
            app_data: None,
            local_app_data: None,
            system_root: None,
        },
    )
}

fn names(paths: impl IntoIterator<Item = PathBuf>) -> Vec<String> {
    paths
        .into_iter()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect()
}

#[test]
fn an_old_folder_is_forgotten_but_git_and_dependencies_never_are() -> TestResult {
    let (_dir, root, rules) = demo()?;
    // Le jeu de démo date ses fichiers avant 2026-09 ; « maintenant » = 10 ans plus tard.
    let later = UNIX_EPOCH + Duration::from_secs(1_790_000_000 + 10 * 365 * 86_400);

    let forgotten = forgotten_folders(&root, &rules, Duration::from_secs(2 * 365 * 86_400), later)?;

    // Dix ans plus tard, les notes aussi sont oubliées ; le dépôt git et les dépendances ne
    // le sont jamais. Sous macOS, Calculette.app est un paquet (une application) : jamais
    // proposé ; ailleurs, ce n'est qu'un dossier ordinaire.
    let expected = if cfg!(target_os = "macos") {
        vec!["Notes", "Vieux projet 2019"]
    } else {
        vec!["Calculette.app", "Notes", "Vieux projet 2019"]
    };
    assert_eq!(names(forgotten.into_iter().map(|f| f.path)), expected);
    Ok(())
}

/// Écrit `bytes` octets dans `path` et le date (accès et modification) de `days` jours.
fn old_file(path: &Path, bytes: usize, days: u64) -> std::io::Result<()> {
    fs::write(path, vec![b'x'; bytes])?;
    let then = SystemTime::now() - Duration::from_secs(days * 86_400);
    fs::File::options()
        .write(true)
        .open(path)?
        .set_times(fs::FileTimes::new().set_accessed(then).set_modified(then))
}

// Vieux téléchargements : installeurs, archives, téléchargements inachevés et dossiers qui
// n'ont pas servi depuis le seuil ; jamais ce qui est récent, caché, une application ou un
// dépôt git.
#[test]
fn old_downloads_are_found_but_never_recent_hidden_or_protected_items() -> TestResult {
    use organizer_core::analysis::{DownloadKind, old_downloads};
    let dir = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let downloads = dir.path().canonicalize()?.join("Downloads");
    for sub in ["Projet décompressé", "Appli.app/Contents", "depot/.git"] {
        fs::create_dir_all(downloads.join(sub))?;
    }
    old_file(&downloads.join("installeur.dmg"), 300, 400)?;
    old_file(&downloads.join("archive.zip"), 200, 400)?;
    old_file(&downloads.join("Projet décompressé/index.html"), 100, 400)?;
    old_file(&downloads.join("film.mp4.crdownload"), 50, 400)?;
    old_file(&downloads.join("Appli.app/Contents/Info.plist"), 10, 400)?;
    old_file(&downloads.join("depot/README.md"), 10, 400)?;
    old_file(&downloads.join(".cache"), 10, 400)?;
    old_file(&downloads.join("facture-recente.pdf"), 500, 3)?;
    let rules = rules_for(dir.path())?;

    let found = old_downloads(
        &downloads,
        &rules,
        Duration::from_secs(90 * 86_400),
        SystemTime::now(),
    )?;

    let mut expected = vec![
        ("installeur.dmg", DownloadKind::Installer),
        ("archive.zip", DownloadKind::Archive),
        ("Projet décompressé", DownloadKind::Folder),
        ("film.mp4.crdownload", DownloadKind::Unfinished),
    ];
    if !cfg!(target_os = "macos") {
        // Hors macOS, « Appli.app » n'est qu'un dossier ordinaire.
        expected.push(("Appli.app", DownloadKind::Folder));
    }
    let got: Vec<(String, DownloadKind)> = found
        .iter()
        .filter_map(|f| Some((f.path.file_name()?.to_string_lossy().into_owned(), f.kind)))
        .collect();
    let expected: Vec<(String, DownloadKind)> = expected
        .into_iter()
        .map(|(n, k)| (n.to_owned(), k))
        .collect();
    assert_eq!(got, expected);
    assert_eq!(found[0].bytes, 300);
    Ok(())
}

// Versions d'un même fichier (« devis.pdf », « devis (1).pdf ») au contenu différent : la plus
// récente est gardée ; une copie identique est un doublon exact, pas une version ; « cours
// 1 » et « cours 2 » sont deux fichiers différents ; deux dossiers différents ne se mêlent pas.
#[test]
fn versions_of_a_file_are_grouped_and_the_newest_is_kept() -> TestResult {
    use organizer_core::analysis::versions_in;
    use organizer_core::cloud::NoCloud;
    let dir = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let home = dir.path().canonicalize()?;
    let downloads = home.join("Downloads");
    let documents = home.join("Documents");
    fs::create_dir_all(&downloads)?;
    fs::create_dir_all(&documents)?;
    old_file(&downloads.join("devis.pdf"), 10, 10)?;
    old_file(&downloads.join("devis (1).pdf"), 12, 5)?;
    old_file(&downloads.join("devis (2).pdf"), 10, 20)?;
    old_file(&downloads.join("cours 1.pdf"), 7, 9)?;
    old_file(&downloads.join("cours 2.pdf"), 8, 8)?;
    old_file(&downloads.join("notes.txt"), 3, 9)?;
    old_file(&documents.join("notes copie.txt"), 4, 8)?;
    let rules = rules_for(&home)?;

    let (groups, complete) = versions_in(&[downloads.clone(), documents], &rules, &NoCloud, None);

    assert!(complete);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].newest, downloads.join("devis (1).pdf"));
    assert_eq!(
        names(groups[0].older.iter().map(|(p, _)| p.clone())),
        vec!["devis.pdf"]
    );
    Ok(())
}

/// Écrit un fichier modifié à `at` (accès compris).
fn file_at(path: &Path, at: SystemTime) -> std::io::Result<()> {
    fs::write(path, "x")?;
    fs::File::options()
        .write(true)
        .open(path)?
        .set_times(fs::FileTimes::new().set_accessed(at).set_modified(at))
}

// Reprendre mon travail : les fichiers modifiés à la suite forment une séance ; une pause plus
// longue que l'écart en ouvre une autre ; avant la période, caché ou dans le futur : ignoré.
#[test]
fn work_sessions_group_files_modified_one_after_the_other() -> TestResult {
    use organizer_core::analysis::work_sessions;
    let dir = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let home = dir.path().canonicalize()?;
    let docs = home.join("Documents");
    fs::create_dir_all(docs.join("Stage"))?;
    let now = SystemTime::now();
    let minutes = |m: u64| now - Duration::from_secs(m * 60);
    // Séance d'hier : 3 fichiers en 40 minutes.
    file_at(&docs.join("Stage/rapport.docx"), minutes(24 * 60))?;
    file_at(&docs.join("Stage/annexes.pdf"), minutes(24 * 60 - 20))?;
    file_at(&docs.join("budget.xlsx"), minutes(24 * 60 - 40))?;
    // Séance de ce matin, 3 h plus tard que la précédente au moins.
    file_at(&docs.join("cours.md"), minutes(120))?;
    // Ignorés : trop vieux, caché, dans le futur.
    file_at(&docs.join("vieux.txt"), minutes(30 * 24 * 60))?;
    file_at(&docs.join(".brouillon"), minutes(100))?;
    file_at(&docs.join("futur.txt"), now + Duration::from_secs(3600))?;
    let rules = rules_for(&home)?;

    let (sessions, complete) = work_sessions(
        &[docs],
        &rules,
        now - Duration::from_secs(14 * 86_400),
        now,
        Duration::from_secs(45 * 60),
        None,
    );

    assert!(complete);
    assert_eq!(sessions.len(), 2);
    assert_eq!(
        names(sessions[0].files.iter().map(|(p, _)| p.clone())),
        vec!["cours.md"]
    );
    assert_eq!(
        names(sessions[1].files.iter().map(|(p, _)| p.clone())),
        vec!["budget.xlsx", "annexes.pdf", "rapport.docx"]
    );
    assert!(sessions[1].start < sessions[1].end);
    Ok(())
}

// Les copies d'un dossier constitué (« Dossier de location - … ») sont voulues : ni doublons
// à jeter, ni documents sensibles qui traînent.
#[test]
fn copies_in_a_built_file_are_neither_duplicates_nor_loose_sensitive_documents() -> TestResult {
    use organizer_core::analysis::{duplicates_in, sensitive_in};
    use organizer_core::cloud::NoCloud;
    let dir = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let home = dir.path().canonicalize()?;
    let desktop = home.join("Desktop");
    fs::create_dir_all(desktop.join("Dossier de location - 2026-10-26"))?;
    fs::write(desktop.join("RIB.pdf"), "iban")?;
    fs::write(
        desktop.join("Dossier de location - 2026-10-26/03 - RIB.pdf"),
        "iban",
    )?;
    let rules = rules_for(&home)?;
    let roots = [desktop];
    assert!(duplicates_in(&roots, &rules, &NoCloud, None).0.is_empty());
    assert_eq!(
        names(
            sensitive_in(&roots, &rules, &NoCloud, None)
                .0
                .into_iter()
                .map(|f| f.path)
        ),
        vec!["RIB.pdf"]
    );
    Ok(())
}

// Scenario: Un vieux dossier encore utilisé n'est pas oublié
#[test]
fn a_folder_used_recently_is_not_forgotten() -> TestResult {
    let (_dir, root, rules) = demo()?;
    let forgotten = forgotten_folders(
        &root,
        &rules,
        Duration::from_secs(2 * 365 * 86_400),
        SystemTime::now(),
    )?;
    // Le générateur vient d'écrire ces fichiers : leur date d'accès est récente.
    assert!(
        forgotten
            .iter()
            .all(|f| f.path.file_name().is_none_or(|n| n != "mon-site"))
    );
    Ok(())
}

#[test]
fn exact_duplicates_are_found_byte_for_byte() -> TestResult {
    let (_dir, root, rules) = demo()?;
    let groups = duplicates(&root, &rules)?;
    assert_eq!(groups.len(), 1);
    let mut all = names(groups[0].copies.iter().map(|(p, _)| p.clone()));
    all.extend(names([groups[0].keep.clone()]));
    all.sort();
    assert_eq!(
        all,
        vec!["facture-octobre (copie).pdf", "facture-octobre.pdf"]
    );
    Ok(())
}

// Scenarios: Un RIB qui traîne sur le Bureau ; Faux positif évité
#[test]
fn a_valid_iban_is_flagged_and_a_luhn_failure_is_not() -> TestResult {
    let (_dir, root, rules) = demo()?;
    let found = sensitive_files(&root, &rules)?;
    let flagged: Vec<(String, Sensitive)> = found
        .into_iter()
        .filter_map(|f| {
            f.path
                .file_name()
                .map(|n| (n.to_string_lossy().into_owned(), f.kind))
        })
        .collect();
    assert!(flagged.contains(&("rib-banque.txt".into(), Sensitive::Iban)));
    assert!(
        flagged
            .iter()
            .all(|(name, _)| name != "numero-commande.txt")
    );
    Ok(())
}

// Bug : après « Ranger dans Documents sensibles », les mêmes documents étaient proposés de
// nouveau ; un second clic les renommait « (2) ».
#[test]
fn documents_already_put_away_are_not_suggested_again() -> TestResult {
    let dir = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let root = dir.path().canonicalize()?;
    let rules = rules_for(&root)?;
    fs::create_dir_all(root.join("Documents sensibles"))?;
    fs::write(root.join("RIB.pdf"), "x")?;
    fs::write(root.join("Documents sensibles/Passeport.pdf"), "x")?;

    let found = sensitive_files(&root, &rules)?;

    assert_eq!(names(found.into_iter().map(|f| f.path)), vec!["RIB.pdf"]);
    Ok(())
}

#[test]
fn disk_usage_is_measured_not_estimated() -> TestResult {
    let (_dir, root, rules) = demo()?;
    let usage = disk_usage(&root, &rules)?;
    let sum: u64 = usage.by_type.iter().map(|(_, b)| b).sum();
    assert_eq!(sum, usage.total);
    assert!(usage.largest_files.windows(2).all(|w| w[0].1 >= w[1].1));
    Ok(())
}

// Scenario: Recherche par le sens
#[test]
fn searching_by_meaning_finds_the_energy_bill() -> TestResult {
    let (_dir, root, rules) = demo()?;
    let hits = search(&root, &rules, "ma facture d'énergie de mars")?;
    assert_eq!(
        names(hits.into_iter().take(1).map(|(p, _)| p)),
        vec!["Facture EDF mars.pdf"]
    );
    assert!(search(&root, &rules, "  ")?.is_empty());
    Ok(())
}

// « Un dossier avec un nom mais vide : le trouver, puis le supprimer » (corbeille).
#[test]
fn empty_folders_are_found_top_most_only_and_never_in_forbidden_zones() -> TestResult {
    let dir = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let root = dir.path().canonicalize()?;
    let rules = rules_for(&root)?;
    for sub in [
        "Vide",
        "Vide imbriqué/a/b",
        "Plein/sous",
        "Seulement Finder",
        "projet/vide",
        "projet/.git",
        ".cache/vide",
    ] {
        fs::create_dir_all(root.join(sub))?;
    }
    fs::write(root.join("Plein/sous/note.txt"), "x")?;
    fs::write(root.join("Seulement Finder/.DS_Store"), "")?;
    fs::write(root.join("fichier.txt"), "x")?;

    let found = organizer_core::analysis::empty_folders(&root, &rules)?;

    assert_eq!(
        names(found.into_iter().map(|f| f.path)),
        vec!["Seulement Finder", "Vide", "Vide imbriqué"]
    );
    Ok(())
}

// Bug : dans le dossier personnel, Movies/ et Music/ vides étaient proposés à la corbeille
// (puis refusés au moment d'agir). Les dossiers principaux ne sont jamais des suggestions ;
// un dossier vide rangé dedans, si.
#[test]
fn the_main_folders_of_the_account_are_never_suggested() -> TestResult {
    let dir = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let home = dir.path().canonicalize()?;
    let rules = rules_for(&home)?;
    for sub in [
        "Movies",
        "Music",
        "Public/Drop Box",
        "Applications",
        "Desktop",
        "Documents/Vieux/vide",
        "Pictures/Projet",
    ] {
        fs::create_dir_all(home.join(sub))?;
    }
    fs::write(home.join("Documents/note.txt"), "x")?;

    let found = organizer_core::analysis::empty_folders(&home, &rules)?;

    assert_eq!(
        names(found.into_iter().map(|f| f.path)),
        vec!["Vieux", "Projet"]
    );
    Ok(())
}

// Parcours interrompu (tout le dossier personnel peut être long) : rien n'est annoncé vide
// sans avoir été vu en entier.
#[test]
fn an_interrupted_search_never_reports_a_folder_it_did_not_finish() -> TestResult {
    let dir = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let root = dir.path().canonicalize()?;
    let rules = rules_for(&root)?;
    fs::create_dir_all(root.join("Vide"))?;
    let (found, complete) = organizer_core::analysis::empty_folders_until(
        &root,
        &rules,
        Some(std::time::Instant::now()),
    )?;
    assert!(!complete);
    assert!(found.is_empty());
    let (found, complete) = organizer_core::analysis::empty_folders_until(&root, &rules, None)?;
    assert!(complete);
    assert_eq!(names(found.into_iter().map(|f| f.path)), vec!["Vide"]);
    Ok(())
}

// « Montre-moi quel dossier prend de la place » : chaque sous-dossier mesuré en entier.
#[test]
fn every_child_is_measured_and_sorted_by_space() -> TestResult {
    let dir = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let root = dir.path().canonicalize()?;
    fs::create_dir_all(root.join("Vidéos/2024"))?;
    fs::write(root.join("Vidéos/2024/film.mov"), vec![1u8; 300_000])?;
    fs::create_dir_all(root.join("Notes"))?;
    fs::write(root.join("Notes/a.txt"), "a")?;
    fs::write(root.join("gros.zip"), vec![2u8; 100_000])?;

    let rules = rules_for(&root)?;
    let entries = organizer_core::analysis::space_by_child(&root, &rules, None)?;

    assert_eq!(
        names(entries.iter().map(|e| e.path.clone())),
        vec!["Vidéos", "gros.zip", "Notes"]
    );
    assert!(entries[0].is_dir && entries[0].complete && entries[0].files == 1);
    assert!(entries[0].bytes >= 300_000);
    assert!(!entries[1].is_dir);
    Ok(())
}

// Les zones que macOS protège (Bibliothèque, photothèque) sont listées mais jamais
// parcourues : aucune demande d'accès aux données des autres applications.
#[cfg(target_os = "macos")]
#[test]
fn a_photo_library_is_listed_but_never_walked() -> TestResult {
    let dir = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let root = dir.path().canonicalize()?;
    fs::create_dir_all(root.join("Photos Library.photoslibrary/originals"))?;
    fs::write(
        root.join("Photos Library.photoslibrary/originals/IMG.heic"),
        vec![0u8; 50_000],
    )?;
    let rules = rules_for(&root)?;
    let entries = organizer_core::analysis::space_by_child(&root, &rules, None)?;
    assert_eq!(entries.len(), 1);
    assert!(entries[0].protected && entries[0].bytes == 0, "{entries:?}");
    Ok(())
}

// Suggestions sans dossier à choisir : RIB, pièce d'identité, impôts… repérés aussi par le
// nom ; doublons trouvés d'un dossier habituel à l'autre.
#[test]
fn suggestions_cover_the_usual_folders_together() -> TestResult {
    use organizer_core::analysis::{Sensitive, duplicates_in, sensitive_in, usual_folders};
    use organizer_core::cloud::NoCloud;
    let dir = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let home = dir.path().canonicalize()?;
    for sub in ["Desktop", "Downloads", "Documents"] {
        fs::create_dir_all(home.join(sub))?;
    }
    fs::write(home.join("Downloads/RIB Banque.pdf"), "%PDF scanné")?;
    fs::write(home.join("Documents/passeport-2024.jpg"), "jpeg")?;
    fs::write(
        home.join("Documents/tribune.txt"),
        "une tribune, rien de sensible",
    )?;
    fs::write(home.join("Downloads/photo.jpg"), "même contenu")?;
    fs::write(home.join("Desktop/photo (1).jpg"), "même contenu")?;
    let rules = rules_for(&home)?;

    let roots = usual_folders(&home);
    assert_eq!(
        names(roots.clone()),
        vec!["Desktop", "Documents", "Downloads"]
    );

    let (found, complete) = sensitive_in(&roots, &rules, &NoCloud, None);
    assert!(complete);
    let mut kinds: Vec<_> = found
        .iter()
        .map(|f| {
            (
                f.path.file_name().map(|n| n.to_string_lossy().into_owned()),
                f.kind,
            )
        })
        .collect();
    kinds.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        kinds,
        vec![
            (Some("RIB Banque.pdf".into()), Sensitive::Named("RIB")),
            (
                Some("passeport-2024.jpg".into()),
                Sensitive::Named("pièce d'identité")
            ),
        ]
    );

    let (groups, complete) = duplicates_in(&roots, &rules, &NoCloud, None);
    assert!(complete);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].copies.len(), 1);
    Ok(())
}

// Ce que tu perdrais demain : un dossier synchronisé avec iCloud ne compte pas ; ailleurs,
// seuls les fichiers modifiés depuis la dernière sauvegarde (ou tous, sans sauvegarde) ; un
// installeur ou un téléchargement inachevé se retrouve, il ne compte pas.
#[test]
fn what_would_be_lost_is_what_is_neither_in_icloud_nor_backed_up() -> TestResult {
    use organizer_core::backup::exposure;
    let dir = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let home = dir.path().canonicalize()?;
    let documents = home.join("Documents");
    let downloads = home.join("Downloads");
    fs::create_dir_all(&documents)?;
    fs::create_dir_all(&downloads)?;
    let now = SystemTime::now();
    let days = |d: u64| now - Duration::from_secs(d * 86_400);
    file_at(&documents.join("these.docx"), days(1))?;
    file_at(&downloads.join("rapport-stage.pdf"), days(1))?;
    file_at(&downloads.join("ancien.pdf"), days(40))?;
    file_at(&downloads.join("installeur.dmg"), days(1))?;
    file_at(&downloads.join("film.mp4.crdownload"), days(1))?;
    let rules = rules_for(&home)?;
    let roots = [documents.clone(), downloads.clone()];
    let icloud = |p: &Path| p == documents.as_path();

    let since_backup = exposure(&roots, &rules, Some(days(10)), &icloud, None);
    assert_eq!(since_backup.in_icloud, vec![documents.clone()]);
    assert_eq!(
        names(since_backup.files.iter().map(|f| f.path.clone())),
        vec!["rapport-stage.pdf"]
    );

    let never_backed_up = exposure(&roots, &rules, None, &icloud, None);
    assert_eq!(
        names(never_backed_up.files.iter().map(|f| f.path.clone())),
        vec!["rapport-stage.pdf", "ancien.pdf"]
    );
    Ok(())
}

/// État cloud factice : tout fichier dont le nom commence par « nuage » est resté dans le cloud.
struct FakeCloud;

impl organizer_core::cloud::CloudSync for FakeCloud {
    fn state(&self, path: &Path) -> organizer_core::cloud::CloudState {
        if path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("nuage"))
        {
            organizer_core::cloud::CloudState::NotDownloaded
        } else {
            organizer_core::cloud::CloudState::Local
        }
    }
}

// iCloud sur ce Mac : les fichiers restés dans le cloud sont listés (sans être lus), cachés
// exclus ; un paquet compte pour un seul élément.
#[test]
fn files_left_in_the_cloud_are_listed_without_reading_them() -> TestResult {
    use organizer_core::analysis::cloud_only;
    let dir = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let drive = dir.path().canonicalize()?.join("iCloud Drive");
    fs::create_dir_all(drive.join("Cours"))?;
    fs::create_dir_all(drive.join("nuage-rapport.pages/Data"))?;
    fs::write(drive.join("nuage-rapport.pages/Data/x"), "x")?;
    fs::write(drive.join("Cours/nuage-chapitre1.pdf"), "123456")?;
    fs::write(drive.join("Cours/local.pdf"), "x")?;
    fs::write(drive.join(".nuage-cache"), "x")?;

    let (found, complete) = cloud_only(std::slice::from_ref(&drive), &FakeCloud, None);

    assert!(complete);
    assert_eq!(
        names(found.iter().map(|(p, _)| p.clone())),
        vec!["nuage-chapitre1.pdf", "nuage-rapport.pages"]
    );
    assert_eq!(found[0].1, 6);
    Ok(())
}

#[test]
fn a_disk_catalogue_notes_names_only_and_says_when_it_stopped() -> TestResult {
    use organizer_core::disks::{catalog, search};
    let dir = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let disk = dir.path().canonicalize()?;
    fs::create_dir_all(disk.join("Photos/2023"))?;
    fs::write(disk.join("Photos/2023/plage.jpg"), "jpg")?;
    fs::create_dir_all(disk.join("Montage.fcpbundle/Media"))?;
    fs::write(disk.join("Montage.fcpbundle/Media/clip.mov"), "mov")?;
    fs::create_dir_all(disk.join(".Spotlight-V100"))?;
    fs::write(disk.join(".Spotlight-V100/store"), "index")?;
    let before = fs::read(disk.join("Photos/2023/plage.jpg"))?;

    let full = catalog(&disk, "Archives", "U", SystemTime::now(), None, 100);
    let paths: Vec<&str> = full.files.iter().map(|f| f.path.as_str()).collect();
    // Un paquet compte pour un seul élément ; les dossiers cachés du système sont ignorés.
    assert_eq!(paths, ["Montage.fcpbundle", "Photos/2023/plage.jpg"]);
    assert!(full.complete);
    assert_eq!(fs::read(disk.join("Photos/2023/plage.jpg"))?, before);

    let partial = catalog(&disk, "Archives", "U", SystemTime::now(), None, 1);
    assert_eq!(partial.files.len(), 1);
    assert!(!partial.complete, "arrêté avant la fin : catalogue partiel");

    let catalogs = [full];
    let hits = search(&catalogs, "photos 2023", 10);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].catalog.name, "Archives");
    assert!(search(&catalogs, "", 10).is_empty());
    Ok(())
}
