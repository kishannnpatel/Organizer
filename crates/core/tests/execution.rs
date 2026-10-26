//! Scénarios « Annuler un rangement » et « Pas d'écrasement » (features/organisateur.feature),
//! plus la reprise après crash et les revérifications de l'exécuteur (docs/THREATS.md F1–F4).
//! Tout se passe dans des dossiers temporaires.

use std::fs;
use std::path::{Path, PathBuf};

use organizer_core::exec::{ExecError, MoveError, execute, recover, undo_last};
use organizer_core::forbidden::{ForbiddenReason, ForbiddenRules, Platform, RulesError, UserDirs};
use organizer_core::identity::FileIdentity;
use organizer_core::journal::{Direction, Journal, Record};
use organizer_core::plan::{Plan, Scheme, propose};
use organizer_core::policy::{Action, Consent, PolicyReason};
use organizer_core::scan::{Depth, scan};

mod common;

use common::{DirTrash, approve_plan, review_with};

type TestResult = Result<(), Box<dyn std::error::Error>>;

struct Sandbox {
    _dir: tempfile::TempDir,
    _journal_dir: tempfile::TempDir,
    _trash_dir: tempfile::TempDir,
    trash: DirTrash,
    root: PathBuf,
    journal_path: PathBuf,
    rules: ForbiddenRules,
}

impl Sandbox {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let journal_dir = tempfile::Builder::new()
            .prefix("organizer-journal-")
            .tempdir()?;
        let root = dir.path().canonicalize()?;
        let rules = rules_for(&root)?;
        let trash_dir = tempfile::Builder::new()
            .prefix("organizer-trash-")
            .tempdir()?;
        Ok(Sandbox {
            trash: DirTrash::new(trash_dir.path()),
            _trash_dir: trash_dir,
            journal_path: journal_dir.path().join("journal.jsonl"),
            _dir: dir,
            _journal_dir: journal_dir,
            root,
            rules,
        })
    }

    fn journal(&self) -> Result<Journal, Box<dyn std::error::Error>> {
        Ok(Journal::open(&self.journal_path)?)
    }

    fn plan(&self, depth: Depth) -> Result<Plan, Box<dyn std::error::Error>> {
        let report = scan(&self.root, &self.rules, depth)?;
        Ok(propose(&report, Scheme::ByType, &self.rules))
    }

    fn write(&self, relative: &str, content: &str) -> std::io::Result<PathBuf> {
        let path = self.root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, content)?;
        Ok(path)
    }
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

fn read(path: &Path) -> std::io::Result<String> {
    fs::read_to_string(path)
}

// Scenario: Annuler un rangement
#[test]
fn undo_puts_the_twenty_files_back_where_they_were() -> TestResult {
    let sandbox = Sandbox::new()?;
    let names: Vec<String> = (0..20)
        .map(|i| format!("fichier-{i:02}.{}", ["pdf", "jpg", "mp3", "zip"][i % 4]))
        .collect();
    for (i, name) in names.iter().enumerate() {
        sandbox.write(name, &format!("contenu {i}"))?;
    }
    let mut journal = sandbox.journal()?;

    let applied = execute(
        &mut journal,
        &sandbox.rules,
        &sandbox.trash,
        approve_plan(&sandbox.rules, &sandbox.plan(Depth::TopLevel)?),
    )?;
    assert_eq!(applied.moved.len(), 20, "{:?}", applied.failed);
    assert!(names.iter().all(|name| !sandbox.root.join(name).exists()));

    let undone = undo_last(&mut journal, &sandbox.rules, &sandbox.trash)?;
    assert_eq!(undone.moved.len(), 20, "{:?}", undone.failed);
    for (i, name) in names.iter().enumerate() {
        assert_eq!(read(&sandbox.root.join(name))?, format!("contenu {i}"));
    }
    // Les dossiers créés par le rangement, redevenus vides, ont disparu.
    let leftovers: Vec<_> = fs::read_dir(&sandbox.root)?
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
    // Rien de plus à annuler.
    assert!(matches!(
        undo_last(&mut journal, &sandbox.rules, &sandbox.trash),
        Err(ExecError::NothingToUndo)
    ));
    Ok(())
}

// Scenario: Pas d'écrasement en cas de conflit
#[test]
fn an_existing_destination_is_never_overwritten() -> TestResult {
    let sandbox = Sandbox::new()?;
    sandbox.write("Documents/rapport.pdf", "déjà rangée")?;
    sandbox.write("rapport.pdf", "nouvelle")?;
    let mut journal = sandbox.journal()?;

    let report = execute(
        &mut journal,
        &sandbox.rules,
        &sandbox.trash,
        approve_plan(&sandbox.rules, &sandbox.plan(Depth::TopLevel)?),
    )?;

    assert_eq!(report.moved.len(), 1);
    assert_eq!(
        read(&sandbox.root.join("Documents/rapport.pdf"))?,
        "déjà rangée"
    );
    assert_eq!(
        read(&sandbox.root.join("Documents/rapport (2).pdf"))?,
        "nouvelle"
    );
    Ok(())
}

#[test]
fn two_files_of_the_same_name_in_one_plan_both_survive() -> TestResult {
    let sandbox = Sandbox::new()?;
    sandbox.write("2023/rapport.pdf", "2023")?;
    sandbox.write("2024/rapport.pdf", "2024")?;
    let mut journal = sandbox.journal()?;

    let report = execute(
        &mut journal,
        &sandbox.rules,
        &sandbox.trash,
        approve_plan(&sandbox.rules, &sandbox.plan(Depth::Recursive)?),
    )?;

    assert_eq!(report.moved.len(), 2);
    let mut contents = vec![
        read(&sandbox.root.join("Documents/rapport.pdf"))?,
        read(&sandbox.root.join("Documents/rapport (2).pdf"))?,
    ];
    contents.sort();
    assert_eq!(contents, vec!["2023", "2024"]);
    Ok(())
}

#[test]
fn a_file_changed_after_the_preview_stays_put() -> TestResult {
    let sandbox = Sandbox::new()?;
    let path = sandbox.write("rapport.pdf", "version 1")?;
    let plan = sandbox.plan(Depth::TopLevel)?;
    fs::write(&path, "version 2, plus longue")?;
    let mut journal = sandbox.journal()?;

    let report = execute(
        &mut journal,
        &sandbox.rules,
        &sandbox.trash,
        approve_plan(&sandbox.rules, &plan),
    )?;

    assert!(report.moved.is_empty());
    assert_eq!(report.failed[0].error, MoveError::SourceChanged);
    assert_eq!(read(&path)?, "version 2, plus longue");
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_category_folder_swapped_for_a_link_after_the_preview_is_refused() -> TestResult {
    let sandbox = Sandbox::new()?;
    let outside = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let path = sandbox.write("rapport.pdf", "x")?;
    let approved = approve_plan(&sandbox.rules, &sandbox.plan(Depth::TopLevel)?);
    // Le lien apparaît entre la revue et l'exécution.
    std::os::unix::fs::symlink(outside.path(), sandbox.root.join("Documents"))?;
    let mut journal = sandbox.journal()?;

    let report = execute(&mut journal, &sandbox.rules, &sandbox.trash, approved)?;

    assert!(report.moved.is_empty());
    assert!(matches!(
        report.failed[0].error,
        MoveError::DestinationUnusable(_)
    ));
    assert!(path.exists());
    assert_eq!(fs::read_dir(outside.path())?.count(), 0);
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_source_swapped_for_a_link_after_the_preview_is_refused() -> TestResult {
    let sandbox = Sandbox::new()?;
    let path = sandbox.write("rapport.pdf", "x")?;
    let approved = approve_plan(&sandbox.rules, &sandbox.plan(Depth::TopLevel)?);
    // La source devient un lien entre la revue et l'exécution.
    let elsewhere = sandbox.write("autre/secret.txt", "secret")?;
    fs::remove_file(&path)?;
    std::os::unix::fs::symlink(&elsewhere, &path)?;
    let mut journal = sandbox.journal()?;

    let report = execute(&mut journal, &sandbox.rules, &sandbox.trash, approved)?;

    assert!(report.moved.is_empty());
    assert_eq!(report.failed[0].error, MoveError::SourceChanged);
    Ok(())
}

#[test]
fn undo_never_overwrites_a_file_that_took_the_original_place() -> TestResult {
    let sandbox = Sandbox::new()?;
    sandbox.write("notes.txt", "rangées")?;
    let mut journal = sandbox.journal()?;
    execute(
        &mut journal,
        &sandbox.rules,
        &sandbox.trash,
        approve_plan(&sandbox.rules, &sandbox.plan(Depth::TopLevel)?),
    )?;
    sandbox.write("notes.txt", "nouvelles")?;

    let report = undo_last(&mut journal, &sandbox.rules, &sandbox.trash)?;

    assert_eq!(report.moved.len(), 1);
    assert_eq!(read(&sandbox.root.join("notes.txt"))?, "nouvelles");
    assert_eq!(read(&sandbox.root.join("notes (2).txt"))?, "rangées");
    Ok(())
}

#[test]
fn undo_keeps_a_created_folder_that_is_no_longer_empty() -> TestResult {
    let sandbox = Sandbox::new()?;
    sandbox.write("a.pdf", "a")?;
    let mut journal = sandbox.journal()?;
    execute(
        &mut journal,
        &sandbox.rules,
        &sandbox.trash,
        approve_plan(&sandbox.rules, &sandbox.plan(Depth::TopLevel)?),
    )?;
    sandbox.write("Documents/ajout-utilisateur.pdf", "à garder")?;

    let report = undo_last(&mut journal, &sandbox.rules, &sandbox.trash)?;

    assert_eq!(report.kept_dirs, vec![sandbox.root.join("Documents")]);
    assert_eq!(
        read(&sandbox.root.join("Documents/ajout-utilisateur.pdf"))?,
        "à garder"
    );
    Ok(())
}

/// Écrit dans le journal un lot interrompu juste après l'intention de déplacer `from`.
fn interrupted_batch(journal: &mut Journal, root: &Path, from: &Path, to: &Path) -> TestResult {
    let identity = FileIdentity::of(&fs::symlink_metadata(from)?);
    journal.append(&Record::BatchStarted {
        batch: 1,
        root: root.to_path_buf(),
        direction: Direction::Apply,
        undoes: None,
        at_unix: 0,
    })?;
    journal.append(&Record::Intent {
        batch: 1,
        seq: 1,
        from: from.to_path_buf(),
        to: to.to_path_buf(),
        identity,
    })?;
    Ok(())
}

#[test]
fn after_a_crash_before_acting_the_file_is_where_it_was() -> TestResult {
    let sandbox = Sandbox::new()?;
    let from = sandbox.write("a.pdf", "a")?;
    let to = sandbox.root.join("Documents/a.pdf");
    let mut journal = sandbox.journal()?;
    interrupted_batch(&mut journal, &sandbox.root, &from, &to)?;

    assert!(matches!(
        execute(
            &mut journal,
            &sandbox.rules,
            &sandbox.trash,
            approve_plan(&sandbox.rules, &sandbox.plan(Depth::TopLevel)?)
        ),
        Err(ExecError::NeedsRecovery)
    ));
    let report = recover(&mut journal, &sandbox.trash)?;

    assert_eq!(report.not_started, vec![from.clone()]);
    assert_eq!(read(&from)?, "a");
    // Le journal est de nouveau propre : un rangement peut reprendre.
    assert_eq!(
        execute(
            &mut journal,
            &sandbox.rules,
            &sandbox.trash,
            approve_plan(&sandbox.rules, &sandbox.plan(Depth::TopLevel)?)
        )?
        .moved
        .len(),
        1
    );
    Ok(())
}

#[test]
fn after_a_crash_between_link_and_unlink_the_move_is_completed() -> TestResult {
    let sandbox = Sandbox::new()?;
    let from = sandbox.write("a.pdf", "a")?;
    let to = sandbox.root.join("Documents/a.pdf");
    let mut journal = sandbox.journal()?;
    interrupted_batch(&mut journal, &sandbox.root, &from, &to)?;
    fs::create_dir(sandbox.root.join("Documents"))?;
    fs::hard_link(&from, &to)?;

    let report = recover(&mut journal, &sandbox.trash)?;

    assert_eq!(report.completed.len(), 1);
    assert!(!from.exists());
    assert_eq!(read(&to)?, "a");
    Ok(())
}

#[test]
fn after_a_crash_once_the_move_was_done_it_is_recorded_as_done() -> TestResult {
    let sandbox = Sandbox::new()?;
    let from = sandbox.write("a.pdf", "a")?;
    let to = sandbox.root.join("Documents/a.pdf");
    let mut journal = sandbox.journal()?;
    interrupted_batch(&mut journal, &sandbox.root, &from, &to)?;
    fs::create_dir(sandbox.root.join("Documents"))?;
    fs::hard_link(&from, &to)?;
    fs::remove_file(&from)?;

    let report = recover(&mut journal, &sandbox.trash)?;

    assert_eq!(report.completed.len(), 1);
    // Le déplacement terminé par la reprise peut être annulé comme les autres.
    let undone = undo_last(&mut journal, &sandbox.rules, &sandbox.trash)?;
    assert_eq!(undone.moved.len(), 1);
    assert_eq!(read(&from)?, "a");
    Ok(())
}

#[test]
fn a_crash_never_deletes_a_different_file_found_at_the_destination() -> TestResult {
    let sandbox = Sandbox::new()?;
    let from = sandbox.write("a.pdf", "le mien")?;
    let to = sandbox.write("Documents/a.pdf", "celui d'un autre")?;
    let mut journal = sandbox.journal()?;
    interrupted_batch(&mut journal, &sandbox.root, &from, &to)?;

    let report = recover(&mut journal, &sandbox.trash)?;

    assert_eq!(report.not_started, vec![from.clone()]);
    assert_eq!(read(&from)?, "le mien");
    assert_eq!(read(&to)?, "celui d'un autre");
    Ok(())
}

#[test]
fn an_interrupted_undo_can_be_resumed_for_the_files_left_behind() -> TestResult {
    let sandbox = Sandbox::new()?;
    sandbox.write("a.pdf", "a")?;
    sandbox.write("b.pdf", "b")?;
    let mut journal = sandbox.journal()?;
    execute(
        &mut journal,
        &sandbox.rules,
        &sandbox.trash,
        approve_plan(&sandbox.rules, &sandbox.plan(Depth::TopLevel)?),
    )?;
    // L'utilisateur a renommé b.pdf entre-temps : la première annulation ne le trouve pas.
    let moved_b = sandbox.root.join("Documents/b.pdf");
    let renamed_b = sandbox.root.join("Documents/b-renomme.pdf");
    fs::rename(&moved_b, &renamed_b)?;

    let first = undo_last(&mut journal, &sandbox.rules, &sandbox.trash)?;
    assert_eq!(first.moved.len(), 1);
    assert_eq!(first.failed[0].error, MoveError::SourceMissing);

    fs::rename(&renamed_b, &moved_b)?;
    let second = undo_last(&mut journal, &sandbox.rules, &sandbox.trash)?;
    assert_eq!(second.moved.len(), 1, "seul b.pdf restait à faire revenir");
    assert_eq!(read(&sandbox.root.join("a.pdf"))?, "a");
    assert_eq!(read(&sandbox.root.join("b.pdf"))?, "b");
    assert!(!sandbox.root.join("Documents").exists());
    Ok(())
}

#[test]
fn a_same_size_edit_after_the_preview_is_still_detected() -> TestResult {
    let sandbox = Sandbox::new()?;
    let path = sandbox.write("rapport.txt", "version A")?;
    let plan = sandbox.plan(Depth::TopLevel)?;
    fs::write(&path, "version B")?;
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
    fs::File::options()
        .write(true)
        .open(&path)?
        .set_modified(later)?;
    let mut journal = sandbox.journal()?;

    let report = execute(
        &mut journal,
        &sandbox.rules,
        &sandbox.trash,
        approve_plan(&sandbox.rules, &plan),
    )?;

    assert_eq!(report.failed[0].error, MoveError::SourceChanged);
    assert_eq!(read(&path)?, "version B");
    Ok(())
}

#[cfg(target_os = "macos")]
#[test]
fn names_differing_only_by_case_collide_like_the_file_system_says() -> TestResult {
    let sandbox = Sandbox::new()?;
    sandbox.write("Documents/Rapport.pdf", "ancienne")?;
    sandbox.write("rapport.pdf", "nouvelle")?;
    let mut journal = sandbox.journal()?;

    let report = execute(
        &mut journal,
        &sandbox.rules,
        &sandbox.trash,
        approve_plan(&sandbox.rules, &sandbox.plan(Depth::TopLevel)?),
    )?;

    assert_eq!(
        report.moved[0].to,
        sandbox.root.join("Documents/rapport (2).pdf")
    );
    assert_eq!(
        read(&sandbox.root.join("Documents/Rapport.pdf"))?,
        "ancienne"
    );
    Ok(())
}

#[test]
fn a_forged_plan_cannot_leave_the_root_nor_take_a_hidden_file() -> TestResult {
    let sandbox = Sandbox::new()?;
    sandbox.write("a.pdf", "a")?;
    let hidden = sandbox.write(".secret/cle.txt", "clé")?;
    let plan = sandbox.plan(Depth::TopLevel)?;
    let mut escape = plan.moves[0].clone();
    escape.to = sandbox.root.join("Documents/../../evade.pdf");
    let mut stolen = plan.moves[0].clone();
    stolen.from = hidden.clone();
    stolen.identity = FileIdentity::of(&fs::symlink_metadata(&hidden)?);
    let actions = [escape, stolen]
        .into_iter()
        .map(|m| Action::Move {
            from: m.from,
            to: m.to,
            identity: m.identity,
        })
        .collect();

    let review = review_with(&sandbox.root, &sandbox.rules, actions, Consent::Validated);

    assert!(review.approved.actions().is_empty());
    assert!(matches!(
        review.refused[0].reason,
        PolicyReason::OutsideRoot(_)
    ));
    assert!(matches!(
        review.refused[1].reason,
        PolicyReason::Forbidden(_, ForbiddenReason::Hidden)
    ));
    assert_eq!(read(&hidden)?, "clé");
    Ok(())
}

#[cfg(unix)]
#[test]
fn after_a_crash_a_new_file_at_the_old_name_does_not_hide_a_finished_move() -> TestResult {
    let sandbox = Sandbox::new()?;
    let from = sandbox.write("rapport.pdf", "rangée")?;
    let to = sandbox.root.join("Documents/rapport.pdf");
    let mut journal = sandbox.journal()?;
    interrupted_batch(&mut journal, &sandbox.root, &from, &to)?;
    fs::create_dir(sandbox.root.join("Documents"))?;
    fs::hard_link(&from, &to)?;
    fs::remove_file(&from)?;
    // L'utilisateur retélécharge un fichier du même nom.
    fs::write(&from, "retéléchargée")?;

    let report = recover(&mut journal, &sandbox.trash)?;

    assert_eq!(report.completed.len(), 1);
    assert_eq!(read(&from)?, "retéléchargée");
    assert_eq!(read(&to)?, "rangée");
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_parent_folder_swapped_for_a_link_after_the_review_is_refused() -> TestResult {
    let sandbox = Sandbox::new()?;
    let outside = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let file = sandbox.write("sous/rapport.pdf", "le mien")?;
    let approved = approve_plan(&sandbox.rules, &sandbox.plan(Depth::Recursive)?);
    // « sous » devient un lien vers un dossier ailleurs, qui contient un fichier homonyme.
    fs::rename(sandbox.root.join("sous"), sandbox.root.join("sous-reel"))?;
    fs::write(outside.path().join("rapport.pdf"), "pas à moi")?;
    std::os::unix::fs::symlink(outside.path(), sandbox.root.join("sous"))?;
    let mut journal = sandbox.journal()?;

    let report = execute(&mut journal, &sandbox.rules, &sandbox.trash, approved)?;

    assert!(report.moved.is_empty());
    assert_eq!(
        fs::read_to_string(outside.path().join("rapport.pdf"))?,
        "pas à moi"
    );
    assert!(!file.exists() || fs::read_to_string(&file)? == "pas à moi");
    Ok(())
}

// Bilan mensuel : calculé à partir du journal, jamais estimé.
#[test]
fn the_monthly_summary_counts_what_really_happened() -> TestResult {
    let sandbox = Sandbox::new()?;
    sandbox.write("a.pdf", "a")?;
    sandbox.write("b.txt", "b")?;
    let mut journal = sandbox.journal()?;
    execute(
        &mut journal,
        &sandbox.rules,
        &sandbox.trash,
        approve_plan(&sandbox.rules, &sandbox.plan(Depth::TopLevel)?),
    )?;
    undo_last(&mut journal, &sandbox.rules, &sandbox.trash)?;

    let months = organizer_core::exec::monthly_summary(&journal)?;

    assert_eq!(months.len(), 1);
    assert_eq!((months[0].moved, months[0].undone), (2, 2));
    assert_eq!(months[0].month.len(), 7);
    Ok(())
}

// « Même plus tard, je veux savoir où sont mes fichiers » : la trace vient du journal.
#[test]
fn whereabouts_follow_a_file_through_apply_undo_and_apply_again() -> TestResult {
    use organizer_core::exec::{Place, whereabouts};
    let sandbox = Sandbox::new()?;
    sandbox.write("facture-mars.pdf", "a")?;
    let mut journal = sandbox.journal()?;
    let approve = |s: &Sandbox| -> Result<_, Box<dyn std::error::Error>> {
        Ok(approve_plan(&s.rules, &s.plan(Depth::TopLevel)?))
    };
    execute(
        &mut journal,
        &sandbox.rules,
        &sandbox.trash,
        approve(&sandbox)?,
    )?;

    let first = whereabouts(&journal)?;
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].original, sandbox.root.join("facture-mars.pdf"));
    let Place::At(now) = &first[0].place else {
        return Err(format!("{:?}", first[0].place).into());
    };
    assert!(now.ends_with("facture-mars.pdf") && now != &first[0].original);
    assert!(first[0].still_there);

    undo_last(&mut journal, &sandbox.rules, &sandbox.trash)?;
    let back = whereabouts(&journal)?;
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].place, Place::BackInPlace);
    assert!(back[0].still_there);

    execute(
        &mut journal,
        &sandbox.rules,
        &sandbox.trash,
        approve(&sandbox)?,
    )?;
    let again = whereabouts(&journal)?;
    assert_eq!(again.len(), 1, "{again:?}");
    assert_eq!(again[0].original, sandbox.root.join("facture-mars.pdf"));
    assert!(matches!(again[0].place, Place::At(_)));
    Ok(())
}

// « Effacer mes données » : l'historique disparaît, les fichiers restent où ils sont.
#[test]
fn forgetting_the_history_keeps_the_files_where_they_are() -> TestResult {
    use organizer_core::exec::{forget_history, whereabouts};
    let sandbox = Sandbox::new()?;
    sandbox.write("facture.pdf", "a")?;
    let mut journal = sandbox.journal()?;
    execute(
        &mut journal,
        &sandbox.rules,
        &sandbox.trash,
        approve_plan(&sandbox.rules, &sandbox.plan(Depth::TopLevel)?),
    )?;
    let moved_to = match &whereabouts(&journal)?[0].place {
        organizer_core::exec::Place::At(path) => path.clone(),
        other => return Err(format!("{other:?}").into()),
    };

    forget_history(&mut journal)?;

    assert!(whereabouts(&journal)?.is_empty());
    assert!(matches!(
        undo_last(&mut journal, &sandbox.rules, &sandbox.trash),
        Err(ExecError::NothingToUndo)
    ));
    assert!(moved_to.exists());
    // Le journal reste utilisable après coup.
    sandbox.write("autre.pdf", "b")?;
    execute(
        &mut journal,
        &sandbox.rules,
        &sandbox.trash,
        approve_plan(&sandbox.rules, &sandbox.plan(Depth::TopLevel)?),
    )?;
    assert_eq!(whereabouts(&journal)?.len(), 1);
    Ok(())
}

// Constituer un dossier : une copie est un nouveau fichier identique, l'original ne bouge pas,
// rien n'est écrasé (« (2) »), et « Annuler » met les copies à la corbeille et retire le
// dossier créé s'il est vide.
#[test]
fn a_copy_is_identical_never_overwrites_and_is_undone() -> TestResult {
    let sandbox = Sandbox::new()?;
    let rib = sandbox.write("Documents/RIB.pdf", "iban FR76")?;
    let id = sandbox.write("Documents/Passeport.pdf", "passeport")?;
    let copy = |from: &PathBuf, to: &str| -> Result<Action, std::io::Error> {
        Ok(Action::Copy {
            from: from.clone(),
            to: sandbox.root.join(to),
            identity: FileIdentity::of(&fs::symlink_metadata(from)?),
            rendered: None,
        })
    };
    let approved = common::approve(
        &sandbox.root,
        &sandbox.rules,
        vec![
            copy(&rib, "Dossier/RIB.pdf")?,
            copy(&id, "Dossier/RIB.pdf")?,
        ],
    );
    let mut journal = sandbox.journal()?;
    let report = execute(&mut journal, &sandbox.rules, &sandbox.trash, approved)?;

    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.copied.len(), 2);
    assert_eq!(fs::read_to_string(&rib)?, "iban FR76");
    assert_eq!(
        fs::read_to_string(sandbox.root.join("Dossier/RIB.pdf"))?,
        "iban FR76"
    );
    assert_eq!(
        fs::read_to_string(sandbox.root.join("Dossier/RIB (2).pdf"))?,
        "passeport"
    );

    let undone = undo_last(&mut journal, &sandbox.rules, &sandbox.trash)?;
    assert_eq!(undone.trashed.len(), 2);
    assert!(
        !sandbox.root.join("Dossier").exists(),
        "dossier créé, vide, retiré"
    );
    assert_eq!(fs::read_to_string(&rib)?, "iban FR76");
    assert_eq!(fs::read_to_string(&id)?, "passeport");
    assert!(matches!(
        undo_last(&mut journal, &sandbox.rules, &sandbox.trash),
        Err(ExecError::NothingToUndo)
    ));
    Ok(())
}

// Une copie modifiée depuis (l'utilisateur l'a complétée) n'est pas jetée par « Annuler » ;
// elle est signalée, et l'annulation suivante ne bute plus dessus.
#[test]
fn a_copy_changed_since_is_left_alone_by_undo() -> TestResult {
    let sandbox = Sandbox::new()?;
    let rib = sandbox.write("RIB.pdf", "iban")?;
    let approved = common::approve(
        &sandbox.root,
        &sandbox.rules,
        vec![Action::Copy {
            from: rib.clone(),
            to: sandbox.root.join("Dossier/RIB.pdf"),
            identity: FileIdentity::of(&fs::symlink_metadata(&rib)?),
            rendered: None,
        }],
    );
    let mut journal = sandbox.journal()?;
    execute(&mut journal, &sandbox.rules, &sandbox.trash, approved)?;
    fs::write(
        sandbox.root.join("Dossier/RIB.pdf"),
        "iban, annoté à la main",
    )?;

    let undone = undo_last(&mut journal, &sandbox.rules, &sandbox.trash)?;

    assert!(undone.trashed.is_empty());
    assert_eq!(undone.failed.len(), 1);
    assert_eq!(
        fs::read_to_string(sandbox.root.join("Dossier/RIB.pdf"))?,
        "iban, annoté à la main"
    );
    assert!(matches!(
        undo_last(&mut journal, &sandbox.rules, &sandbox.trash),
        Err(ExecError::NothingToUndo)
    ));
    Ok(())
}

// Les politiques refusent une copie vers l'endroit même de l'original, ou hors de la racine.
#[test]
fn a_copy_onto_itself_or_outside_the_root_is_refused() -> TestResult {
    let sandbox = Sandbox::new()?;
    let rib = sandbox.write("RIB.pdf", "iban")?;
    let identity = FileIdentity::of(&fs::symlink_metadata(&rib)?);
    let review = review_with(
        &sandbox.root,
        &sandbox.rules,
        vec![
            Action::Copy {
                from: rib.clone(),
                to: rib.clone(),
                identity: identity.clone(),
                rendered: None,
            },
            Action::Copy {
                from: rib.clone(),
                to: PathBuf::from("/tmp/ailleurs/RIB.pdf"),
                identity,
                rendered: None,
            },
        ],
        Consent::Validated,
    );
    assert!(review.approved.actions().is_empty());
    assert!(matches!(
        review.refused[0].reason,
        PolicyReason::AlreadyThere(_)
    ));
    assert!(matches!(
        review.refused[1].reason,
        PolicyReason::OutsideRoot(_)
    ));
    Ok(())
}

// Une copie filigranée : le nouveau fichier reçoit le document préparé, l'original ne bouge
// pas, « Annuler » la met à la corbeille ; un original modifié entre la préparation et
// l'exécution n'est pas copié (le filigrane viendrait d'une autre version).
#[test]
fn a_rendered_copy_gets_the_prepared_content_and_is_undone() -> TestResult {
    use organizer_core::policy::Rendered;
    let sandbox = Sandbox::new()?;
    let id = sandbox.write("Documents/Passeport.jpg", "photo du passeport")?;
    let identity = FileIdentity::of(&fs::symlink_metadata(&id)?);
    let stamped = Rendered::new(b"%PDF-1.4 filigrane".to_vec());
    let approved = common::approve(
        &sandbox.root,
        &sandbox.rules,
        vec![Action::Copy {
            from: id.clone(),
            to: sandbox.root.join("Dossier/01 - Pièce d'identité.pdf"),
            identity: identity.clone(),
            rendered: Some(stamped.clone()),
        }],
    );
    let mut journal = sandbox.journal()?;
    let report = execute(&mut journal, &sandbox.rules, &sandbox.trash, approved)?;
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let copy = sandbox.root.join("Dossier/01 - Pièce d'identité.pdf");
    assert_eq!(fs::read(&copy)?, b"%PDF-1.4 filigrane");
    assert_eq!(fs::read_to_string(&id)?, "photo du passeport");

    let undone = undo_last(&mut journal, &sandbox.rules, &sandbox.trash)?;
    assert_eq!(undone.trashed.len(), 1);
    assert!(!copy.exists());

    // Original changé après la préparation : refusé à l'exécution.
    let approved = common::approve(
        &sandbox.root,
        &sandbox.rules,
        vec![Action::Copy {
            from: id.clone(),
            to: sandbox.root.join("Dossier/01 - Pièce d'identité.pdf"),
            identity,
            rendered: Some(stamped),
        }],
    );
    fs::write(&id, "autre photo, plus longue")?;
    let report = execute(&mut journal, &sandbox.rules, &sandbox.trash, approved)?;
    assert_eq!(report.failed.len(), 1);
    assert!(!copy.exists());
    Ok(())
}
