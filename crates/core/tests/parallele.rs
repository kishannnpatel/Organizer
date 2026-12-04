//! Analyses réparties sur plusieurs cœurs : mêmes résultats qu'un parcours un par un.
//! Tous les fichiers sont créés dans des dossiers temporaires.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use organizer_core::analysis::duplicates;
use organizer_core::assistant::content_search;
use organizer_core::forbidden::{ForbiddenRules, Platform, RulesError, UserDirs};
use organizer_core::scan::{Depth, scan, scan_one_thread};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn sandbox() -> std::io::Result<tempfile::TempDir> {
    tempfile::Builder::new().prefix("organizer-test-").tempdir()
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

/// Arborescence piégée sur plusieurs niveaux : dépôt git, node_modules, paquet macOS,
/// environnement Python, dossier caché, liens symboliques, fichiers aux noms proches.
fn tricky_tree(root: &Path) -> std::io::Result<()> {
    for a in ["a", "a b", "a.b", "Z", "é"] {
        for b in ["1", "10", "2", "sous dossier"] {
            for c in ["x", "y"] {
                let dir = root.join(a).join(b).join(c);
                fs::create_dir_all(&dir)?;
                fs::write(dir.join("f.txt"), format!("{a}/{b}/{c}"))?;
                fs::write(dir.join("Majuscule.TXT"), "majuscules")?;
            }
            fs::write(root.join(a).join(b).join("g.pdf"), "pdf")?;
        }
        fs::write(root.join(a).join("haut.txt"), "haut")?;
    }
    fs::write(root.join("racine.txt"), "racine")?;
    fs::create_dir_all(root.join("a/1/x/projet/.git"))?;
    fs::write(root.join("a/1/x/projet/code.rs"), "fn main() {}")?;
    fs::create_dir_all(root.join("a/node_modules/lib"))?;
    fs::write(root.join("a/node_modules/lib/index.js"), "")?;
    fs::create_dir_all(root.join("a b/2/Outil.app/Contents"))?;
    fs::write(root.join("a b/2/Outil.app/Contents/Info.plist"), "")?;
    fs::create_dir_all(root.join("Z/10/venv"))?;
    fs::write(root.join("Z/10/venv/pyvenv.cfg"), "")?;
    fs::create_dir_all(root.join("é/.cache/profond"))?;
    fs::write(root.join("é/.cache/profond/secret.txt"), "")?;
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.join("a"), root.join("Z/lien vers a"))?;
        std::os::unix::fs::symlink(root.join("racine.txt"), root.join("a/1/lien.txt"))?;
    }
    Ok(())
}

#[test]
fn the_parallel_walk_sees_exactly_what_one_thread_sees() -> TestResult {
    let dir = sandbox()?;
    let root = dir.path().canonicalize()?;
    tricky_tree(&root)?;
    let rules = rules_for(&root)?;
    for depth in [Depth::Recursive, Depth::TopLevel] {
        let many = scan(&root, &rules, depth)?;
        let one = scan_one_thread(&root, &rules, depth)?;
        assert_eq!(many, one, "{depth:?}");
    }
    let report = scan(&root, &rules, Depth::Recursive)?;
    assert!(
        report.files.len() > 100,
        "les sous-dossiers profonds sont parcourus"
    );
    let seen = |name: &str| report.files.iter().any(|f| f.path.ends_with(name));
    assert!(seen("a b/sous dossier/y/Majuscule.TXT"));
    assert!(!seen("code.rs") && !seen("index.js") && !seen("Info.plist"));
    assert!(!seen("pyvenv.cfg") && !seen("secret.txt"));
    Ok(())
}

#[cfg(unix)]
#[test]
fn an_unreadable_folder_deep_down_is_reported_the_same_way() -> TestResult {
    use std::os::unix::fs::PermissionsExt;
    let dir = sandbox()?;
    let root = dir.path().canonicalize()?;
    tricky_tree(&root)?;
    let locked = [root.join("a/2"), root.join("Z/1/y")];
    for path in &locked {
        fs::set_permissions(path, fs::Permissions::from_mode(0o000))?;
    }
    let rules = rules_for(&root)?;
    let many = scan(&root, &rules, Depth::Recursive);
    let one = scan_one_thread(&root, &rules, Depth::Recursive);
    for path in &locked {
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    }
    assert_eq!(many?, one?);
    Ok(())
}

/// Écrit `size` octets dont seul l'octet `at` vaut `mark`.
fn write_marked(path: &Path, size: usize, at: usize, mark: u8) -> std::io::Result<()> {
    let mut data = vec![7u8; size];
    if let Some(byte) = data.get_mut(at) {
        *byte = mark;
    }
    fs::write(path, data)
}

#[test]
fn large_files_of_the_same_size_are_told_apart_wherever_they_differ() -> TestResult {
    let dir = sandbox()?;
    let root = dir.path().canonicalize()?;
    let size = 300 * 1024;
    // Début différent : écartés dès le début du fichier.
    write_marked(&root.join("debut 1.mov"), size, 0, 1)?;
    write_marked(&root.join("debut 2.mov"), size, 0, 2)?;
    // Même début, fin différente, groupe de trois : l'empreinte entière les sépare.
    write_marked(&root.join("fin 1.mov"), size + 1, size, 1)?;
    write_marked(&root.join("fin 2.mov"), size + 1, size, 2)?;
    write_marked(&root.join("fin 3.mov"), size + 1, size, 3)?;
    // Même début, fin différente, groupe de deux : comparés octet par octet.
    write_marked(&root.join("paire 1.mov"), size + 2, size + 1, 1)?;
    write_marked(&root.join("paire 2.mov"), size + 2, size + 1, 2)?;
    // Vrais doublons : trois gros identiques, deux gros identiques, deux petits identiques.
    for name in ["trio a.mov", "trio b.mov", "trio c.mov"] {
        write_marked(&root.join(name), size + 3, 10, 9)?;
    }
    for name in ["duo a.mov", "duo b.mov"] {
        write_marked(&root.join(name), size + 4, size, 9)?;
    }
    for name in ["petit a.txt", "petit b.txt"] {
        fs::write(root.join(name), "même petit contenu")?;
    }
    let groups = duplicates(&root, &rules_for(&root)?)?;
    let found: Vec<(String, Vec<String>)> = groups
        .iter()
        .map(|g| {
            let name = |p: &PathBuf| {
                p.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            };
            let mut copies: Vec<String> = g.copies.iter().map(|(p, _)| name(p)).collect();
            copies.sort();
            (name(&g.keep), copies)
        })
        .collect();
    assert_eq!(found.len(), 3, "{found:?}");
    let mut all: Vec<String> = found
        .iter()
        .flat_map(|(keep, copies)| std::iter::once(keep.clone()).chain(copies.clone()))
        .collect();
    all.sort();
    assert_eq!(
        all,
        [
            "duo a.mov",
            "duo b.mov",
            "petit a.txt",
            "petit b.txt",
            "trio a.mov",
            "trio b.mov",
            "trio c.mov"
        ]
    );
    // Le plus gros gain d'abord : trois copies de 300 Ko avant une seule.
    assert_eq!(found[0].1.len(), 2);
    assert_eq!(
        groups,
        duplicates(&root, &rules_for(&root)?)?,
        "même ordre à chaque fois"
    );
    Ok(())
}

#[test]
fn content_search_gives_the_most_recent_matches_first_up_to_the_limit() -> TestResult {
    let dir = sandbox()?;
    let root = dir.path().canonicalize()?;
    let base = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    for n in 0..60u64 {
        let path = root.join(format!("note {n:02}.txt"));
        let text = if n % 3 == 0 {
            "le code wifi est chaton"
        } else {
            "rien à voir"
        };
        fs::write(&path, text)?;
        fs::File::options()
            .write(true)
            .open(&path)?
            .set_modified(base + Duration::from_secs(n * 60))?;
    }
    let rules = rules_for(&root)?;
    for _ in 0..10 {
        let found = content_search(&root, &rules, "code WIFI", 5)?;
        let names: Vec<String> = found
            .iter()
            .filter_map(|f| f.path.file_name().map(|n| n.to_string_lossy().into_owned()))
            .collect();
        assert_eq!(
            names,
            [
                "note 57.txt",
                "note 54.txt",
                "note 51.txt",
                "note 48.txt",
                "note 45.txt"
            ]
        );
    }
    Ok(())
}
