//! Scénarios « La suppression passe par la corbeille native », « Archiver sans perte » et
//! « Confirmation renforcée » (features/nettoyage.feature), de la revue des politiques à
//! l'exécution. La corbeille est un dossier temporaire ; la vraie corbeille de chaque OS
//! est testée dans `organizer-os`.

mod common;

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use common::{DirTrash, approve, make_old, review_with};
use organizer_core::exec::{BatchReport, ExecError, MoveError, execute, recover, undo_last};
use organizer_core::forbidden::{ForbiddenReason, ForbiddenRules, Platform, RulesError, UserDirs};
use organizer_core::identity::FileIdentity;
use organizer_core::journal::{Direction, Journal, Record};
use organizer_core::policy::{Action, Consent, PolicyReason};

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

impl Sandbox {
    fn run(&mut self, action: Action) -> Result<BatchReport, ExecError> {
        let approved = approve(&self.root, &self.rules, vec![action]);
        execute(&mut self.journal, &self.rules, &self.trash, approved)
    }

    fn trash(
        &mut self,
        path: &Path,
        identity: Option<FileIdentity>,
    ) -> Result<BatchReport, ExecError> {
        self.run(Action::Trash {
            path: path.to_path_buf(),
            identity,
        })
    }

    fn archive(&mut self, folder: &Path) -> Result<BatchReport, ExecError> {
        self.run(Action::Archive {
            folder: folder.to_path_buf(),
        })
    }
}

fn write(path: &Path, content: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)
}

/// Un vieux dossier sans rien de protégé (ni photo, ni papier, ni code).
fn folder(root: &Path) -> std::io::Result<PathBuf> {
    let folder = root.join("Vieux projet");
    write(&folder.join("notes.txt"), "notes")?;
    write(&folder.join("images/plan.svg"), "svg")?;
    fs::create_dir_all(folder.join("vide"))?;
    make_old(&folder, 400)?;
    Ok(folder)
}

fn old_file(root: &Path, name: &str, content: &str) -> std::io::Result<PathBuf> {
    let path = root.join(name);
    write(&path, content)?;
    make_old(&path, 400)?;
    Ok(path)
}

// Scenario: La suppression passe par la corbeille native
#[test]
fn a_confirmed_folder_goes_to_the_trash_and_nothing_is_deleted() -> TestResult {
    let mut s = sandbox()?;
    let folder = folder(&s.root)?;

    let report = s.trash(&folder, None)?;

    assert_eq!(report.trashed.len(), 1);
    assert!(!folder.exists());
    let in_trash = report.trashed[0].in_trash.clone().ok_or("emplacement")?;
    assert_eq!(fs::read_to_string(in_trash.join("notes.txt"))?, "notes");
    // Et l'annulation le fait revenir, intact.
    let undone = undo_last(&mut s.journal, &s.rules, &s.trash)?;
    assert_eq!(undone.moved.len(), 1);
    assert_eq!(fs::read_to_string(folder.join("images/plan.svg"))?, "svg");
    assert_eq!(s.trash.len()?, 0);
    Ok(())
}

#[test]
fn a_folder_hiding_a_git_repository_or_a_hidden_folder_is_refused() -> TestResult {
    let s = sandbox()?;
    let with_git = folder(&s.root)?;
    fs::create_dir_all(with_git.join("code/.git"))?;
    let with_hidden = s.root.join("Autre");
    fs::create_dir_all(with_hidden.join(".dotfiles"))?;
    write(&with_hidden.join(".DS_Store"), "")?;
    make_old(&with_hidden, 400)?;

    let review = review_with(
        &s.root,
        &s.rules,
        vec![
            Action::Trash {
                path: with_git.clone(),
                identity: None,
            },
            Action::Archive {
                folder: with_hidden.clone(),
            },
        ],
        Consent::ValidatedTwice,
    );

    assert!(review.approved.actions().is_empty());
    assert!(matches!(
        review.refused[0].reason,
        PolicyReason::Forbidden(_, ForbiddenReason::GitRepository)
    ));
    assert!(matches!(
        review.refused[1].reason,
        PolicyReason::Forbidden(_, ForbiddenReason::Hidden)
    ));
    Ok(())
}

#[test]
fn a_file_changed_after_the_review_is_not_trashed() -> TestResult {
    let mut s = sandbox()?;
    let file = old_file(&s.root, "ancien.txt", "v1")?;
    let identity = FileIdentity::of(&fs::symlink_metadata(&file)?);
    let approved = approve(
        &s.root,
        &s.rules,
        vec![Action::Trash {
            path: file.clone(),
            identity: Some(identity),
        }],
    );
    write(&file, "v2 plus longue")?;

    let report = execute(&mut s.journal, &s.rules, &s.trash, approved)?;

    assert_eq!(report.failed[0].error, MoveError::SourceChanged);
    assert_eq!(fs::read_to_string(&file)?, "v2 plus longue");
    Ok(())
}

#[test]
fn a_trash_failure_leaves_the_item_in_place_and_says_so() -> TestResult {
    let mut s = sandbox()?;
    s.trash.broken = true;
    let file = old_file(&s.root, "a.txt", "a")?;

    let report = s.trash(&file, None)?;

    assert!(matches!(report.failed[0].error, MoveError::TrashFailed(_)));
    assert!(file.exists());
    Ok(())
}

// Scenario: Confirmation renforcée
#[test]
fn sixty_items_need_a_second_confirmation() -> TestResult {
    let s = sandbox()?;
    let mut actions = Vec::new();
    for i in 0..60 {
        let path = old_file(&s.root, &format!("vieux-{i}.txt"), "x")?;
        actions.push(Action::Trash {
            path,
            identity: None,
        });
    }

    let once = review_with(&s.root, &s.rules, actions.clone(), Consent::Validated);
    assert!(once.approved.actions().is_empty());
    assert_eq!(once.refused.len(), 60);
    assert!(matches!(
        once.refused[0].reason,
        PolicyReason::NeedsSecondConfirmation { items: 60, .. }
    ));

    let twice = review_with(&s.root, &s.rules, actions, Consent::ValidatedTwice);
    assert_eq!(twice.approved.actions().len(), 60);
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

    let report = s.archive(&folder)?;

    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let (_, archive, summary) = &report.archives[0];
    assert_eq!(archive, &s.root.join("Vieux projet.zip"));
    assert_eq!(summary.files, 2);
    assert_eq!(summary.bytes, 8);
    assert_eq!(read_entry(archive, "notes.txt")?, "notes");
    assert_eq!(read_entry(archive, "images/plan.svg")?, "svg");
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
fn photos_are_archived_never_trashed() -> TestResult {
    let s = sandbox()?;
    let album = s.root.join("Vacances 2019");
    write(&album.join("IMG_0001.HEIC"), "photo")?;
    make_old(&album, 2000)?;

    let review = review_with(
        &s.root,
        &s.rules,
        vec![Action::Trash {
            path: album.clone(),
            identity: None,
        }],
        Consent::ValidatedTwice,
    );

    assert!(review.approved.actions().is_empty());
    let refusal = &review.refused[0];
    assert!(matches!(refusal.reason, PolicyReason::Protected(..)));
    // Le repli proposé au moteur : archiver.
    assert_eq!(refusal.suggestion, Some(Action::Archive { folder: album }));
    Ok(())
}

#[test]
fn an_existing_archive_name_is_never_overwritten() -> TestResult {
    let mut s = sandbox()?;
    let folder = folder(&s.root)?;
    write(&s.root.join("Vieux projet.zip"), "une autre archive")?;

    let report = s.archive(&folder)?;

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

    let report = s.archive(&folder)?;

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

    let report = s.archive(&folder)?;

    assert!(matches!(report.failed[0].error, MoveError::TrashFailed(_)));
    assert_eq!(
        report.archives.len(),
        1,
        "l'archive vérifiée est bien signalée"
    );
    assert!(folder.join("notes.txt").exists());
    assert_eq!(
        read_entry(&s.root.join("Vieux projet.zip"), "notes.txt")?,
        "notes"
    );
    assert!(
        recover(&mut s.journal, &s.trash)?
            .needs_attention
            .is_empty()
    );
    Ok(())
}

#[test]
fn undo_keeps_the_archive_when_its_folder_could_not_come_back() -> TestResult {
    let mut s = sandbox()?;
    let folder = folder(&s.root)?;
    s.archive(&folder)?;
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
    let file = old_file(&s.root, "a.txt", "a")?;
    s.trash(&file, None)?;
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
        folder,
        archive: user_zip.clone(),
    })?;

    let report = recover(&mut s.journal, &s.trash)?;

    assert_eq!(fs::read_to_string(&user_zip)?, "archive de l'utilisateur");
    assert!(report.needs_attention.is_empty());
    assert_eq!(s.trash.len()?, 0);
    Ok(())
}

#[test]
fn a_photo_slipped_into_a_folder_after_the_review_is_not_trashed_with_it() -> TestResult {
    let mut s = sandbox()?;
    let folder = folder(&s.root)?;
    let approved = approve(
        &s.root,
        &s.rules,
        vec![Action::Trash {
            path: folder.clone(),
            identity: None,
        }],
    );
    write(&folder.join("IMG_0001.HEIC"), "photo")?;

    let report = execute(&mut s.journal, &s.rules, &s.trash, approved)?;

    assert_eq!(report.failed[0].error, MoveError::SourceChanged);
    assert!(folder.join("IMG_0001.HEIC").exists());
    Ok(())
}

#[test]
fn moving_a_file_into_a_folder_trashed_by_the_same_batch_is_refused() -> TestResult {
    let s = sandbox()?;
    let folder = folder(&s.root)?;
    let photo = s.root.join("photo.jpg");
    write(&photo, "photo")?;
    let actions = vec![
        Action::Move {
            identity: FileIdentity::of(&fs::symlink_metadata(&photo)?),
            from: photo.clone(),
            to: folder.join("photo.jpg"),
        },
        Action::Trash {
            path: folder.clone(),
            identity: None,
        },
    ];

    let review = review_with(&s.root, &s.rules, actions, Consent::ValidatedTwice);

    assert_eq!(
        review.approved.actions().len(),
        1,
        "seul le déplacement passe"
    );
    assert!(matches!(
        review.refused[0].reason,
        PolicyReason::OverlapsAnotherAction(_)
    ));
    Ok(())
}

#[test]
fn the_reviewed_identity_replaces_the_proposed_one() -> TestResult {
    let s = sandbox()?;
    let file = old_file(&s.root, "vieux.txt", "x")?;
    let observed = FileIdentity::of(&fs::symlink_metadata(&file)?);

    let approved = approve(
        &s.root,
        &s.rules,
        vec![Action::Trash {
            path: file.clone(),
            identity: None,
        }],
    );

    assert_eq!(
        approved.actions()[0].action(),
        &Action::Trash {
            path: file,
            identity: Some(observed)
        }
    );
    Ok(())
}
