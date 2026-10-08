//! Scénarios de features/organisateur.feature couverts par l'incrément 1.
//! Tous les fichiers sont créés dans des dossiers temporaires.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use organizer_core::forbidden::{ForbiddenReason, ForbiddenRules, Platform, RulesError, UserDirs};
use organizer_core::plan::{Scheme, propose};
use organizer_core::scan::{Depth, ScanError, SkipReason, scan};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Dossier temporaire sans point en tête de nom (sinon il serait « caché », donc interdit).
fn sandbox() -> std::io::Result<tempfile::TempDir> {
    tempfile::Builder::new().prefix("organizer-test-").tempdir()
}

/// Règles du système courant ; le dossier de l'utilisateur est simulé par le bac à sable.
fn rules_for(home: &Path) -> Result<ForbiddenRules, RulesError> {
    ForbiddenRules::new(
        Platform::current(),
        &UserDirs {
            home: home.canonicalize().map_or_else(
                |_| home.to_string_lossy().into_owned(),
                |p| p.to_string_lossy().into_owned(),
            ),
            app_data: None,
            local_app_data: None,
            system_root: None,
        },
    )
}

/// Empreinte complète d'une arborescence : chemin → (taille, date de modification, contenu).
type Snapshot = BTreeMap<PathBuf, (u64, SystemTime, Vec<u8>)>;

fn snapshot(root: &Path) -> std::io::Result<Snapshot> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let meta = fs::symlink_metadata(entry.path())?;
            if meta.is_dir() {
                stack.push(entry.path());
                out.insert(entry.path(), (0, meta.modified()?, Vec::new()));
            } else {
                let content = fs::read(entry.path())?;
                out.insert(entry.path(), (meta.len(), meta.modified()?, content));
            }
        }
    }
    Ok(out)
}

const LOOSE_FILES: [&str; 20] = [
    "facture-octobre.pdf",
    "contrat.docx",
    "notes.txt",
    "budget.xlsx",
    "slides.pptx",
    "IMG_0001.JPG",
    "capture.png",
    "scan.heic",
    "DSC0001.ARW",
    "film.mp4",
    "clip.mov",
    "podcast.mp3",
    "voix.m4a",
    "photos.zip",
    "sauvegarde.tar.gz",
    "installeur.dmg",
    "setup.exe",
    "paquet.deb",
    "inconnu.xyz",
    "sans-extension",
];

// Scenario: Rien ne bouge sans validation
#[test]
fn nothing_moves_without_validation() -> TestResult {
    let dir = sandbox()?;
    for (i, name) in LOOSE_FILES.iter().enumerate() {
        fs::write(dir.path().join(name), format!("contenu {i}"))?;
    }
    let before = snapshot(dir.path())?;

    let report = scan(dir.path(), &rules_for(dir.path())?, Depth::TopLevel)?;
    let plan = propose(&report, Scheme::ByType, &rules_for(dir.path())?);

    // Un aperçu de rangement est proposé…
    assert_eq!(plan.moves.len(), 20);
    assert!(plan.moves.iter().all(|m| m.to.starts_with(&report.root)));
    // …et les 20 fichiers sont toujours à leur emplacement d'origine, intacts.
    assert_eq!(snapshot(dir.path())?, before);
    Ok(())
}

// Scenario: Dossiers interdits
#[test]
fn git_repositories_and_dependency_folders_are_never_proposed() -> TestResult {
    let dir = sandbox()?;
    let root = dir.path();
    fs::create_dir_all(root.join("projet/.git"))?;
    fs::write(root.join("projet/.git/config"), "[core]")?;
    fs::create_dir_all(root.join("projet/src"))?;
    fs::write(root.join("projet/src/main.rs"), "fn main() {}")?;
    fs::create_dir_all(root.join("node_modules/paquet"))?;
    fs::write(root.join("node_modules/paquet/index.js"), "")?;
    fs::create_dir_all(root.join("venv/lib"))?;
    fs::write(root.join("venv/pyvenv.cfg"), "home = /usr/bin")?;
    fs::write(root.join("venv/lib/module.py"), "")?;
    fs::write(root.join("facture.pdf"), "pdf")?;

    let report = scan(root, &rules_for(root)?, Depth::Recursive)?;
    let plan = propose(&report, Scheme::ByType, &rules_for(root)?);

    let proposed: Vec<_> = plan.moves.iter().map(|m| m.from.clone()).collect();
    assert_eq!(proposed, vec![report.root.join("facture.pdf")]);

    let reason_of = |name: &str| {
        plan.skipped
            .iter()
            .find(|s| s.path == report.root.join(name))
            .map(|s| s.reason.clone())
    };
    assert_eq!(
        reason_of("projet"),
        Some(SkipReason::Forbidden(ForbiddenReason::GitRepository))
    );
    assert_eq!(
        reason_of("node_modules"),
        Some(SkipReason::Forbidden(ForbiddenReason::NodeModules))
    );
    assert_eq!(
        reason_of("venv"),
        Some(SkipReason::Forbidden(ForbiddenReason::VirtualEnv))
    );
    Ok(())
}

#[test]
fn a_folder_inside_a_git_repository_cannot_be_organized() -> TestResult {
    let dir = sandbox()?;
    fs::create_dir_all(dir.path().join("depot/.git"))?;
    fs::create_dir_all(dir.path().join("depot/docs"))?;

    let result = scan(
        &dir.path().join("depot/docs"),
        &rules_for(dir.path())?,
        Depth::TopLevel,
    );
    assert!(matches!(
        result,
        Err(ScanError::ForbiddenRoot {
            reason: ForbiddenReason::GitRepository,
            ..
        })
    ));
    Ok(())
}

#[test]
fn hidden_files_are_reported_not_proposed() -> TestResult {
    let dir = sandbox()?;
    fs::write(dir.path().join(".DS_Store"), "")?;
    fs::write(dir.path().join("a.pdf"), "")?;

    let report = scan(dir.path(), &rules_for(dir.path())?, Depth::TopLevel)?;
    assert_eq!(report.files.len(), 1);
    assert_eq!(report.files[0].path, report.root.join("a.pdf"));
    assert_eq!(
        report.skipped[0].reason,
        SkipReason::Forbidden(ForbiddenReason::Hidden)
    );
    Ok(())
}

#[test]
fn missing_root_is_an_error_not_an_empty_plan() -> TestResult {
    let dir = sandbox()?;
    let result = scan(
        &dir.path().join("absent"),
        &rules_for(dir.path())?,
        Depth::TopLevel,
    );
    assert!(matches!(result, Err(ScanError::RootUnreadable { .. })));

    fs::write(dir.path().join("fichier.txt"), "")?;
    let result = scan(
        &dir.path().join("fichier.txt"),
        &rules_for(dir.path())?,
        Depth::TopLevel,
    );
    assert!(matches!(result, Err(ScanError::RootNotADirectory(_))));
    Ok(())
}

#[cfg(unix)]
#[test]
fn symbolic_links_are_never_followed_nor_proposed() -> TestResult {
    let dir = sandbox()?;
    let outside = sandbox()?;
    fs::write(outside.path().join("secret.pdf"), "")?;
    std::os::unix::fs::symlink(outside.path(), dir.path().join("lien-dossier"))?;
    std::os::unix::fs::symlink(
        outside.path().join("secret.pdf"),
        dir.path().join("lien.pdf"),
    )?;

    let report = scan(dir.path(), &rules_for(dir.path())?, Depth::Recursive)?;
    assert!(report.files.is_empty());
    assert_eq!(report.skipped.len(), 2);
    assert!(
        report
            .skipped
            .iter()
            .all(|s| s.reason == SkipReason::SymbolicLink)
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn unreadable_folders_are_reported_not_silently_dropped() -> TestResult {
    use std::os::unix::fs::PermissionsExt;
    let dir = sandbox()?;
    let locked = dir.path().join("verrou");
    fs::create_dir(&locked)?;
    fs::write(locked.join("a.pdf"), "")?;
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000))?;

    let report = scan(dir.path(), &rules_for(dir.path())?, Depth::Recursive);
    // Rendre les droits avant toute assertion, pour que le dossier temporaire soit nettoyé.
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755))?;
    let report = report?;
    // root peut tout lire (conteneurs CI) : on ne vérifie alors que l'absence de plantage.
    if report.files.is_empty() {
        assert!(
            report
                .skipped
                .iter()
                .any(|s| matches!(s.reason, SkipReason::Unreadable(_)))
        );
    }
    Ok(())
}

#[test]
fn bare_git_repositories_and_conda_environments_are_never_entered() -> TestResult {
    let dir = sandbox()?;
    let root = dir.path();
    for sub in [
        "projet.git/objects",
        "projet.git/refs",
        "miniconda3/conda-meta",
    ] {
        fs::create_dir_all(root.join(sub))?;
    }
    fs::write(root.join("projet.git/HEAD"), "ref: refs/heads/main")?;
    fs::write(root.join("projet.git/objects/pack.pack"), "")?;
    fs::write(root.join("miniconda3/python.txt"), "")?;

    let report = scan(root, &rules_for(root)?, Depth::Recursive)?;
    assert!(report.files.is_empty(), "{:?}", report.files);
    let reasons: Vec<_> = report.skipped.iter().map(|s| s.reason.clone()).collect();
    assert!(reasons.contains(&SkipReason::Forbidden(ForbiddenReason::GitRepository)));
    assert!(reasons.contains(&SkipReason::Forbidden(ForbiddenReason::VirtualEnv)));
    Ok(())
}

#[cfg(target_os = "macos")]
#[test]
fn macos_packages_are_skipped_whole() -> TestResult {
    let dir = sandbox()?;
    fs::create_dir_all(dir.path().join("Lettre.rtfd"))?;
    fs::write(dir.path().join("Lettre.rtfd/TXT.rtf"), "")?;
    fs::write(dir.path().join("Budget.numbers"), "fichier à plat")?;

    let report = scan(dir.path(), &rules_for(dir.path())?, Depth::Recursive)?;
    let files: Vec<_> = report.files.iter().map(|f| f.path.clone()).collect();
    assert_eq!(files, vec![report.root.join("Budget.numbers")]);
    assert_eq!(
        report.skipped[0].reason,
        SkipReason::Forbidden(ForbiddenReason::Package)
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_symlinked_category_folder_blocks_the_preview_instead_of_escaping_the_root() -> TestResult {
    let dir = sandbox()?;
    let elsewhere = sandbox()?;
    std::os::unix::fs::symlink(elsewhere.path(), dir.path().join("Documents"))?;
    fs::write(dir.path().join("facture.pdf"), "")?;

    let rules = rules_for(dir.path())?;
    let plan = propose(
        &scan(dir.path(), &rules, Depth::TopLevel)?,
        Scheme::ByType,
        &rules,
    );
    assert!(plan.moves.is_empty());
    assert_eq!(plan.blocked.len(), 1);
    Ok(())
}
