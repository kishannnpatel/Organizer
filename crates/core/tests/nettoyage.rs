//! Scénarios « La suppression passe par la corbeille native » et « Archiver sans perte »
//! (features/nettoyage.feature), côté exécuteur. La corbeille est un dossier temporaire ;
//! la vraie corbeille de chaque OS est testée dans `organizer-os`.

mod common;

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use common::DirTrash;
use organizer_core::exec::ExecError;
use organizer_core::exec::{
    MoveError, TrashRequest, UserConfirmation, archive_folder, recover, trash_items, undo_last,
};
use organizer_core::forbidden::{ForbiddenReason, ForbiddenRules, Platform, RulesError, UserDirs};
use organizer_core::identity::FileIdentity;
use organizer_core::journal::{Direction, Journal, Record};

type TestResult = Result<(), Box<dyn std::error::Error>>;

struct Sandbox {
    _dirs: Vec<tempfile::TempDir>,
    root: PathBuf,
    journal: Journal,
    rules: ForbiddenRules,
    trash: DirTrash,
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

fn sandbox() -> Result<Sandbox, Box<dyn std::error::Error>> {
    let root_dir = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let journal_dir = tempfile::Builder::new()
        .prefix("organizer-journal-")
        .tempdir()?;
    let trash_dir = tempfile::Builder::new()
        .prefix("organizer-trash-")
        .tempdir()?;
    let root = root_dir.path().canonicalize()?;
    Ok(Sandbox {
        journal: Journal::open(&journal_dir.path().join("journal.jsonl"))?,
        rules: rules_for(&root)?,
        trash: DirTrash::new(trash_dir.path()),
        root,
        _dirs: vec![root_dir, journal_dir, trash_dir],
    })
}

fn write(path: &Path, content: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)
}

fn folder(root: &Path) -> std::io::Result<PathBuf> {
    let folder = root.join("Vieux projet");
    write(&folder.join("notes.txt"), "notes")?;
    write(&folder.join("images/plan.png"), "png")?;
    fs::create_dir_all(folder.join("vide"))?;
    Ok(folder)
}

// Scenario: La suppression passe par la corbeille native
#[test]
fn a_confirmed_folder_goes_to_the_trash_and_nothing_is_deleted() -> TestResult {
    let mut s = sandbox()?;
    let folder = folder(&s.root)?;
    let request = TrashRequest {
        path: folder.clone(),
        identity: None,
    };

    let report = trash_items(
        &mut s.journal,
        &s.rules,
        &s.trash,
        &s.root,
        &[request],
        UserConfirmation::given(),
    )?;

    assert_eq!(report.trashed.len(), 1);
    assert!(!folder.exists());
    let in_trash = report.trashed[0].in_trash.clone().ok_or("emplacement")?;
    assert_eq!(fs::read_to_string(in_trash.join("notes.txt"))?, "notes");
    // Et l'annulation le fait revenir, intact.
    let undone = undo_last(&mut s.journal, &s.rules, &s.trash)?;
    assert_eq!(undone.moved.len(), 1);
    assert_eq!(fs::read_to_string(folder.join("images/plan.png"))?, "png");
    assert_eq!(s.trash.len()?, 0);
    Ok(())
}

#[test]
fn a_folder_hiding_a_git_repository_is_never_trashed() -> TestResult {
    let mut s = sandbox()?;
    let folder = folder(&s.root)?;
    fs::create_dir_all(folder.join("code/.git"))?;
    let request = TrashRequest {
        path: folder.clone(),
        identity: None,
    };

    let report = trash_items(
        &mut s.journal,
        &s.rules,
        &s.trash,
        &s.root,
        &[request],
        UserConfirmation::given(),
    )?;

    assert!(matches!(
        report.failed[0].error,
        MoveError::ForbiddenContent(_, ForbiddenReason::GitRepository)
    ));
    assert!(folder.join("notes.txt").exists());
    assert_eq!(s.trash.len()?, 0);
    Ok(())
}

#[test]
fn a_file_changed_since_the_review_is_not_trashed() -> TestResult {
    let mut s = sandbox()?;
    let file = s.root.join("ancien.pdf");
    write(&file, "v1")?;
    let identity = FileIdentity::of(&fs::symlink_metadata(&file)?);
    write(&file, "v2 plus longue")?;
    let request = TrashRequest {
        path: file.clone(),
        identity: Some(identity),
    };

    let report = trash_items(
        &mut s.journal,
        &s.rules,
        &s.trash,
        &s.root,
        &[request],
        UserConfirmation::given(),
    )?;

    assert_eq!(report.failed[0].error, MoveError::SourceChanged);
    assert_eq!(fs::read_to_string(&file)?, "v2 plus longue");
    Ok(())
}

#[test]
fn a_trash_failure_leaves_the_item_in_place_and_says_so() -> TestResult {
    let mut s = sandbox()?;
    s.trash.broken = true;
    let file = s.root.join("a.pdf");
    write(&file, "a")?;
    let request = TrashRequest {
        path: file.clone(),
        identity: None,
    };

    let report = trash_items(
        &mut s.journal,
        &s.rules,
        &s.trash,
        &s.root,
        &[request],
        UserConfirmation::given(),
    )?;

    assert!(matches!(report.failed[0].error, MoveError::TrashFailed(_)));
    assert!(file.exists());
    Ok(())
}

#[test]
fn restoring_never_overwrites_what_took_the_place_meanwhile() -> TestResult {
    let mut s = sandbox()?;
    let file = s.root.join("a.pdf");
    write(&file, "jeté")?;
    let request = TrashRequest {
        path: file.clone(),
        identity: None,
    };
    trash_items(
        &mut s.journal,
        &s.rules,
        &s.trash,
        &s.root,
        &[request],
        UserConfirmation::given(),
    )?;
    write(&file, "nouveau")?;

    let report = undo_last(&mut s.journal, &s.rules, &s.trash)?;

    assert!(matches!(report.failed[0].error, MoveError::TrashFailed(_)));
    assert_eq!(fs::read_to_string(&file)?, "nouveau");
    assert_eq!(
        s.trash.len()?,
        1,
        "l'élément jeté est toujours dans la corbeille"
    );
    Ok(())
}

/// Lit une entrée de l'archive, indépendamment du code de vérification de l'exécuteur.
fn read_entry(archive: &Path, name: &str) -> Result<String, Box<dyn std::error::Error>> {
    let mut zip = zip::ZipArchive::new(fs::File::open(archive)?)?;
    let mut content = String::new();
    zip.by_name(name)?.read_to_string(&mut content)?;
    Ok(content)
}

// Scenario: Archiver sans perte
#[test]
fn archiving_keeps_every_byte_and_only_then_trashes_the_folder() -> TestResult {
    let mut s = sandbox()?;
    let folder = folder(&s.root)?;

    let report = archive_folder(
        &mut s.journal,
        &s.rules,
        &s.trash,
        &s.root,
        &folder,
        UserConfirmation::given(),
    )?;

    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let (_, archive, summary) = &report.archives[0];
    assert_eq!(archive, &s.root.join("Vieux projet.zip"));
    assert_eq!(summary.files, 2);
    assert_eq!(summary.bytes, 8);
    assert_eq!(read_entry(archive, "notes.txt")?, "notes");
    assert_eq!(read_entry(archive, "images/plan.png")?, "png");
    assert!(
        zip::ZipArchive::new(fs::File::open(archive)?)?
            .by_name("vide/")
            .is_ok()
    );
    assert!(!folder.exists(), "le dossier est à la corbeille");
    assert_eq!(s.trash.len()?, 1);

    // Annuler : le dossier revient, l'archive devenue inutile part à la corbeille.
    let undone = undo_last(&mut s.journal, &s.rules, &s.trash)?;
    assert!(undone.failed.is_empty(), "{:?}", undone.failed);
    assert_eq!(fs::read_to_string(folder.join("notes.txt"))?, "notes");
    assert!(!archive.exists());
    Ok(())
}

#[test]
fn an_existing_archive_name_is_never_overwritten() -> TestResult {
    let mut s = sandbox()?;
    let folder = folder(&s.root)?;
    write(&s.root.join("Vieux projet.zip"), "une autre archive")?;

    let report = archive_folder(
        &mut s.journal,
        &s.rules,
        &s.trash,
        &s.root,
        &folder,
        UserConfirmation::given(),
    )?;

    assert_eq!(report.archives[0].1, s.root.join("Vieux projet (2).zip"));
    assert_eq!(
        fs::read_to_string(s.root.join("Vieux projet.zip"))?,
        "une autre archive"
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_folder_with_a_symbolic_link_is_not_archived() -> TestResult {
    let mut s = sandbox()?;
    let folder = folder(&s.root)?;
    std::os::unix::fs::symlink("/etc/hosts", folder.join("lien"))?;

    let report = archive_folder(
        &mut s.journal,
        &s.rules,
        &s.trash,
        &s.root,
        &folder,
        UserConfirmation::given(),
    )?;

    assert!(matches!(report.failed[0].error, MoveError::Archive(_)));
    assert!(folder.join("notes.txt").exists());
    assert!(!s.root.join("Vieux projet.zip").exists());
    Ok(())
}

#[test]
fn if_the_folder_cannot_be_trashed_the_verified_archive_stays_next_to_it() -> TestResult {
    let mut s = sandbox()?;
    let folder = folder(&s.root)?;
    s.trash.broken = true;

    let report = archive_folder(
        &mut s.journal,
        &s.rules,
        &s.trash,
        &s.root,
        &folder,
        UserConfirmation::given(),
    )?;

    assert!(matches!(report.failed[0].error, MoveError::TrashFailed(_)));
    assert!(folder.join("notes.txt").exists());
    assert_eq!(
        read_entry(&s.root.join("Vieux projet.zip"), "notes.txt")?,
        "notes"
    );
    // Le journal reste propre : pas de reprise nécessaire.
    assert!(
        recover(&mut s.journal, &s.trash)?
            .needs_attention
            .is_empty()
    );
    Ok(())
}

#[test]
fn a_hidden_folder_inside_blocks_trash_and_archive() -> TestResult {
    let mut s = sandbox()?;
    let folder = folder(&s.root)?;
    fs::create_dir_all(folder.join(".dotfiles"))?;
    write(&folder.join(".DS_Store"), "")?;
    let request = TrashRequest {
        path: folder.clone(),
        identity: None,
    };

    let trashed = trash_items(
        &mut s.journal,
        &s.rules,
        &s.trash,
        &s.root,
        &[request],
        UserConfirmation::given(),
    )?;
    let archived = archive_folder(
        &mut s.journal,
        &s.rules,
        &s.trash,
        &s.root,
        &folder,
        UserConfirmation::given(),
    )?;

    for report in [&trashed, &archived] {
        assert!(matches!(
            report.failed[0].error,
            MoveError::ForbiddenContent(_, ForbiddenReason::Hidden)
        ));
    }
    assert!(folder.join("notes.txt").exists());
    assert_eq!(s.trash.len()?, 0);
    Ok(())
}

#[test]
fn undo_keeps_the_archive_when_its_folder_could_not_come_back() -> TestResult {
    let mut s = sandbox()?;
    let folder = folder(&s.root)?;
    archive_folder(
        &mut s.journal,
        &s.rules,
        &s.trash,
        &s.root,
        &folder,
        UserConfirmation::given(),
    )?;
    // L'utilisateur a recréé un dossier du même nom : le sien ne doit pas être écrasé, et
    // l'archive reste le seul exemplaire hors corbeille de l'ancien contenu.
    write(&folder.join("nouveau.txt"), "nouveau")?;

    let undone = undo_last(&mut s.journal, &s.rules, &s.trash)?;

    assert!(matches!(undone.failed[0].error, MoveError::TrashFailed(_)));
    assert!(undone.trashed.is_empty());
    assert_eq!(
        read_entry(&s.root.join("Vieux projet.zip"), "notes.txt")?,
        "notes"
    );
    assert_eq!(fs::read_to_string(folder.join("nouveau.txt"))?, "nouveau");
    Ok(())
}

#[test]
fn an_emptied_trash_does_not_block_undo_forever() -> TestResult {
    let mut s = sandbox()?;
    let file = s.root.join("a.pdf");
    write(&file, "a")?;
    let request = TrashRequest {
        path: file.clone(),
        identity: None,
    };
    trash_items(
        &mut s.journal,
        &s.rules,
        &s.trash,
        &s.root,
        &[request],
        UserConfirmation::given(),
    )?;
    s.trash.emptied = true;

    let first = undo_last(&mut s.journal, &s.rules, &s.trash)?;
    assert!(matches!(first.failed[0].error, MoveError::TrashFailed(_)));
    assert!(matches!(
        undo_last(&mut s.journal, &s.rules, &s.trash),
        Err(ExecError::NothingToUndo)
    ));
    Ok(())
}

#[test]
fn recovery_never_trashes_a_zip_the_organizer_did_not_create() -> TestResult {
    let mut s = sandbox()?;
    let folder = folder(&s.root)?;
    let user_zip = s.root.join("Vieux projet.zip");
    write(&user_zip, "archive de l'utilisateur")?;
    // Crash entre l'intention et la création du fichier : rien n'a été créé par nous.
    s.journal.append(&Record::BatchStarted {
        batch: 1,
        root: s.root.clone(),
        direction: Direction::Apply,
        undoes: None,
        at_unix: 0,
    })?;
    s.journal.append(&Record::ArchiveIntent {
        batch: 1,
        seq: 1,
        folder: folder.clone(),
        archive: user_zip.clone(),
    })?;

    let report = recover(&mut s.journal, &s.trash)?;

    assert_eq!(fs::read_to_string(&user_zip)?, "archive de l'utilisateur");
    assert!(report.needs_attention.is_empty());
    assert_eq!(s.trash.len()?, 0);
    Ok(())
}
