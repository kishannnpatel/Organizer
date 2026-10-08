//! « Processus tué entre deux déplacements → reprise cohérente » (PLAN §5, incrément 2).
//! Le test relance son propre binaire, qui s'arrête net (`abort`) à un point précis de
//! l'exécuteur, puis vérifie la reprise et l'annulation. Lancé par `npm run check` avec
//! la feature `crash-test`.
#![cfg(feature = "crash-test")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use organizer_core::exec::{apply, recover, undo_last};
use organizer_core::forbidden::{ForbiddenRules, Platform, RulesError, UserDirs};
use organizer_core::journal::Journal;
use organizer_core::plan::{Scheme, propose};
use organizer_core::scan::{Depth, scan};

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
    apply(&mut journal, &rules, &plan)?;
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

        let mut journal = Journal::open(&journal_path)?;
        let report = recover(&mut journal)?;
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
        undo_last(&mut journal, &rules)?;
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
