//! « Processus tué entre deux déplacements → reprise cohérente » (PLAN §5, incrément 2).
//! Le test relance son propre binaire, qui s'arrête net (`abort`) à un point précis de
//! l'exécuteur, puis vérifie la reprise et l'annulation. Lancé par `npm run check` avec
//! la feature `crash-test`.
#![cfg(feature = "crash-test")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use organizer_core::exec::{execute, recover, undo_last};
use organizer_core::forbidden::{ForbiddenRules, Platform, RulesError, UserDirs};
use organizer_core::journal::Journal;
use organizer_core::plan::{Scheme, propose};
use organizer_core::policy::Action;
use organizer_core::scan::{Depth, scan};

mod common;

use common::{DirTrash, approve, approve_plan, make_old};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const FILES: [&str; 5] = ["a.pdf", "b.jpg", "c.mp3", "d.zip", "e.txt"];

fn rules_for(root: &Path) -> Result<ForbiddenRules, RulesError> {
    ForbiddenRules::new(
        Platform::current(),
        &UserDirs {
            home: root.to_string_lossy().into_owned(),
            app_data: None,
            local_app_data: None,
            system_root: None,
        },
    )
}

/// Côté enfant : range le dossier reçu et meurt au point demandé. Ne fait rien sinon.
#[test]
fn child_apply_until_crash() -> TestResult {
    let (Ok(root), Ok(journal)) = (
        std::env::var("ORGANIZER_TEST_ROOT"),
        std::env::var("ORGANIZER_TEST_JOURNAL"),
    ) else {
        return Ok(());
    };
    let root = PathBuf::from(root);
    let rules = rules_for(&root)?;
    let plan = propose(
        &scan(&root, &rules, Depth::TopLevel)?,
        Scheme::ByType,
        &rules,
    );
    let mut journal = Journal::open(Path::new(&journal))?;
    let trash_dir = tempfile::Builder::new()
        .prefix("organizer-trash-")
        .tempdir()?;
    execute(
        &mut journal,
        &rules,
        &DirTrash::new(trash_dir.path()),
        approve_plan(&rules, &plan),
    )?;
    Ok(())
}

#[test]
fn a_process_killed_between_two_moves_recovers_consistently() -> TestResult {
    for point in ["after_link:2", "after_unlink:3", "after_link:5"] {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let journal_dir = tempfile::Builder::new()
            .prefix("organizer-journal-")
            .tempdir()?;
        let root = dir.path().canonicalize()?;
        let journal_path = journal_dir.path().join("journal.jsonl");
        for name in FILES {
            fs::write(root.join(name), format!("contenu de {name}"))?;
        }

        let status = Command::new(std::env::current_exe()?)
            .args(["child_apply_until_crash", "--exact", "--test-threads=1"])
            .env("ORGANIZER_TEST_ROOT", &root)
            .env("ORGANIZER_TEST_JOURNAL", &journal_path)
            .env("ORGANIZER_CRASH_AT", point)
            .status()?;
        assert!(!status.success(), "{point} : l'enfant devait être tué");

        let trash_dir = tempfile::Builder::new()
            .prefix("organizer-trash-")
            .tempdir()?;
        let trash = DirTrash::new(trash_dir.path());
        let mut journal = Journal::open(&journal_path)?;
        let report = recover(&mut journal, &trash)?;
        assert!(report.needs_attention.is_empty(), "{point} : {report:?}");
        assert!(report.missing.is_empty(), "{point} : {report:?}");

        // Chaque fichier existe exactement une fois, intact, quelque part sous la racine.
        for name in FILES {
            let copies: Vec<PathBuf> = walk(&root)?
                .into_iter()
                .filter(|path| path.file_name().is_some_and(|n| n == name))
                .collect();
            assert_eq!(copies.len(), 1, "{point} : {name} → {copies:?}");
            assert_eq!(
                fs::read_to_string(&copies[0])?,
                format!("contenu de {name}")
            );
        }

        // Et tout ce qui a bougé peut être annulé.
        let rules = rules_for(&root)?;
        undo_last(&mut journal, &rules, &trash)?;
        for name in FILES {
            assert!(root.join(name).is_file(), "{point} : {name} pas revenu");
        }
    }
    Ok(())
}

fn walk(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            out.extend(walk(&path)?);
        } else {
            out.push(path);
        }
    }
    Ok(out)
}

/// Côté enfant : archive le dossier reçu et meurt juste après avoir créé l'archive.
#[test]
fn child_archive_until_crash() -> TestResult {
    let (Ok(root), Ok(journal), Ok(trash)) = (
        std::env::var("ORGANIZER_TEST_ROOT"),
        std::env::var("ORGANIZER_TEST_JOURNAL"),
        std::env::var("ORGANIZER_TEST_TRASH"),
    ) else {
        return Ok(());
    };
    let root = PathBuf::from(root);
    let rules = rules_for(&root)?;
    let trash = DirTrash::new(Path::new(&trash));
    let mut journal = Journal::open(Path::new(&journal))?;
    let approved = approve(
        &root,
        &rules,
        vec![Action::Archive {
            folder: root.join("dossier"),
        }],
    );
    execute(&mut journal, &rules, &trash, approved)?;
    Ok(())
}

#[test]
fn a_process_killed_while_archiving_leaves_the_folder_untouched() -> TestResult {
    let dir = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let journal_dir = tempfile::Builder::new()
        .prefix("organizer-journal-")
        .tempdir()?;
    let trash_dir = tempfile::Builder::new()
        .prefix("organizer-trash-")
        .tempdir()?;
    let root = dir.path().canonicalize()?;
    let journal_path = journal_dir.path().join("journal.jsonl");
    fs::create_dir(root.join("dossier"))?;
    fs::write(root.join("dossier/a.txt"), "a")?;
    make_old(&root.join("dossier"), 400)?;

    let status = Command::new(std::env::current_exe()?)
        .args(["child_archive_until_crash", "--exact", "--test-threads=1"])
        .env("ORGANIZER_TEST_ROOT", &root)
        .env("ORGANIZER_TEST_JOURNAL", &journal_path)
        .env("ORGANIZER_TEST_TRASH", trash_dir.path())
        .env("ORGANIZER_CRASH_AT", "archive_created:1")
        .status()?;
    assert!(!status.success());
    assert!(
        root.join("dossier.zip").exists(),
        "archive vide laissée par le crash"
    );

    let trash = DirTrash::new(trash_dir.path());
    let mut journal = Journal::open(&journal_path)?;
    let report = recover(&mut journal, &trash)?;

    assert_eq!(fs::read_to_string(root.join("dossier/a.txt"))?, "a");
    assert!(
        !root.join("dossier.zip").exists(),
        "archive incomplète mise à la corbeille"
    );
    assert_eq!(report.needs_attention.len(), 1);
    Ok(())
}

/// Côté enfant : copie un fichier et meurt juste après avoir créé la copie (encore vide).
#[test]
fn child_copy_until_crash() -> TestResult {
    let (Ok(root), Ok(journal), Ok(trash)) = (
        std::env::var("ORGANIZER_TEST_ROOT"),
        std::env::var("ORGANIZER_TEST_JOURNAL"),
        std::env::var("ORGANIZER_TEST_TRASH"),
    ) else {
        return Ok(());
    };
    let root = PathBuf::from(root);
    let rules = rules_for(&root)?;
    let trash = DirTrash::new(Path::new(&trash));
    let mut journal = Journal::open(Path::new(&journal))?;
    let from = root.join("RIB.pdf");
    let identity = organizer_core::identity::FileIdentity::of(&fs::symlink_metadata(&from)?);
    let approved = approve(
        &root,
        &rules,
        vec![Action::Copy {
            from,
            to: root.join("Dossier/RIB.pdf"),
            identity,
            rendered: None,
        }],
    );
    execute(&mut journal, &rules, &trash, approved)?;
    Ok(())
}

#[test]
fn a_process_killed_while_copying_leaves_the_original_and_trashes_the_partial_copy() -> TestResult {
    let dir = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let journal_dir = tempfile::Builder::new()
        .prefix("organizer-journal-")
        .tempdir()?;
    let trash_dir = tempfile::Builder::new()
        .prefix("organizer-trash-")
        .tempdir()?;
    let root = dir.path().canonicalize()?;
    let journal_path = journal_dir.path().join("journal.jsonl");
    fs::write(root.join("RIB.pdf"), "iban")?;

    let status = Command::new(std::env::current_exe()?)
        .args(["child_copy_until_crash", "--exact", "--test-threads=1"])
        .env("ORGANIZER_TEST_ROOT", &root)
        .env("ORGANIZER_TEST_JOURNAL", &journal_path)
        .env("ORGANIZER_TEST_TRASH", trash_dir.path())
        .env("ORGANIZER_CRASH_AT", "copy_created:1")
        .status()?;
    assert!(!status.success());
    assert!(
        root.join("Dossier/RIB.pdf").exists(),
        "copie vide laissée par le crash"
    );

    let trash = DirTrash::new(trash_dir.path());
    let mut journal = Journal::open(&journal_path)?;
    let report = recover(&mut journal, &trash)?;

    assert_eq!(fs::read_to_string(root.join("RIB.pdf"))?, "iban");
    assert!(
        !root.join("Dossier/RIB.pdf").exists(),
        "copie incomplète mise à la corbeille"
    );
    assert_eq!(report.needs_attention.len(), 1);
    assert_eq!(trash.len()?, 1);
    Ok(())
}

/// Côté enfant : met un fichier à la corbeille et meurt avant de l'avoir noté.
#[test]
fn child_trash_until_crash() -> TestResult {
    let (Ok(root), Ok(journal), Ok(trash)) = (
        std::env::var("ORGANIZER_TEST_ROOT"),
        std::env::var("ORGANIZER_TEST_JOURNAL"),
        std::env::var("ORGANIZER_TEST_TRASH_ONLY"),
    ) else {
        return Ok(());
    };
    let root = PathBuf::from(root);
    let rules = rules_for(&root)?;
    let trash = DirTrash::new(Path::new(&trash));
    let mut journal = Journal::open(Path::new(&journal))?;
    let action = Action::Trash {
        path: root.join("vieux.txt"),
        identity: None,
    };
    execute(
        &mut journal,
        &rules,
        &trash,
        approve(&root, &rules, vec![action]),
    )?;
    Ok(())
}

#[test]
fn a_process_killed_right_after_trashing_is_reported_not_lost() -> TestResult {
    let dir = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let journal_dir = tempfile::Builder::new()
        .prefix("organizer-journal-")
        .tempdir()?;
    let trash_dir = tempfile::Builder::new()
        .prefix("organizer-trash-")
        .tempdir()?;
    let root = dir.path().canonicalize()?;
    let journal_path = journal_dir.path().join("journal.jsonl");
    fs::write(root.join("vieux.txt"), "v")?;
    make_old(&root.join("vieux.txt"), 400)?;

    let status = Command::new(std::env::current_exe()?)
        .args(["child_trash_until_crash", "--exact", "--test-threads=1"])
        .env("ORGANIZER_TEST_ROOT", &root)
        .env("ORGANIZER_TEST_JOURNAL", &journal_path)
        .env("ORGANIZER_TEST_TRASH_ONLY", trash_dir.path())
        .env("ORGANIZER_CRASH_AT", "after_trash:1")
        .status()?;
    assert!(!status.success());

    let trash = DirTrash::new(trash_dir.path());
    let mut journal = Journal::open(&journal_path)?;
    let report = recover(&mut journal, &trash)?;

    // Le fichier est dans la corbeille (pas perdu) et la reprise le signale.
    assert_eq!(fs::read_dir(trash_dir.path())?.count(), 1);
    assert_eq!(report.needs_attention.len(), 1);
    // Journal de nouveau propre ; l'annulation, faute d'emplacement connu, abandonne
    // proprement au lieu de bloquer.
    let rules = rules_for(&root)?;
    let undone = undo_last(&mut journal, &rules, &trash)?;
    assert_eq!(undone.failed.len(), 1);
    Ok(())
}
