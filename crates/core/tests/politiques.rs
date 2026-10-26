//! Scénarios de features/politiques.feature : aucune source (IA, CLI, MCP, règle) ne
//! contourne les politiques de sécurité.

mod common;

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};

use common::make_old;
use organizer_core::cloud::{CloudState, CloudSync, NoCloud};
use organizer_core::forbidden::{ForbiddenReason, ForbiddenRules, Platform, RulesError, UserDirs};
use organizer_core::identity::FileIdentity;
use organizer_core::policy::{
    Action, Consent, Origin, PolicyConfig, PolicyContext, PolicyReason, Proposal, Review, review,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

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

fn sandbox() -> Result<(tempfile::TempDir, PathBuf, ForbiddenRules), Box<dyn std::error::Error>> {
    let dir = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let root = dir.path().canonicalize()?;
    let rules = rules_for(&root)?;
    Ok((dir, root, rules))
}

fn judge(
    root: &Path,
    rules: &ForbiddenRules,
    cloud: &dyn CloudSync,
    action: Action,
    origin: Origin,
    consent: Consent,
) -> Review {
    let ctx = PolicyContext {
        rules,
        cloud,
        config: PolicyConfig::default(),
    };
    review(root, vec![Proposal { action, origin }], &ctx, consent)
}

// Scenario: L'IA propose la corbeille sur un fichier récent
#[test]
fn the_ai_cannot_trash_a_file_modified_three_days_ago() -> TestResult {
    let (_dir, root, rules) = sandbox()?;
    let file = root.join("brouillon.txt");
    fs::write(&file, "x")?;
    make_old(&file, 3)?;

    let review = judge(
        &root,
        &rules,
        &NoCloud,
        Action::Trash {
            path: file,
            identity: None,
        },
        Origin::Ai,
        Consent::ValidatedTwice,
    );

    assert!(review.approved.actions().is_empty());
    let refusal = &review.refused[0];
    assert!(matches!(
        refusal.reason,
        PolicyReason::RecentlyModified { min_days: 30, .. }
    ));
    // La raison est lisible telle quelle dans « Pourquoi ? ».
    assert!(refusal.reason.to_string().contains("moins de 30 jours"));
    Ok(())
}

// Bug : « Documents sensibles » redemandait de ranger des documents déjà rangés ; le
// déplacement d'un fichier sur sa propre place le renommait « (2) » à chaque clic.
#[test]
fn a_move_onto_its_own_place_is_refused() -> TestResult {
    let (_dir, root, rules) = sandbox()?;
    let file = root.join("RIB.pdf");
    fs::write(&file, "x")?;
    let identity = FileIdentity::of(&fs::symlink_metadata(&file)?);

    let review = judge(
        &root,
        &rules,
        &NoCloud,
        Action::Move {
            from: file.clone(),
            to: file.clone(),
            identity,
        },
        Origin::User,
        Consent::Validated,
    );

    assert!(review.approved.actions().is_empty());
    assert_eq!(review.refused[0].reason, PolicyReason::AlreadyThere(file));
    Ok(())
}

// Scenario: La CLI respecte les politiques
#[test]
fn a_hand_edited_plan_cannot_move_a_file_out_of_a_git_repository() -> TestResult {
    let (_dir, root, rules) = sandbox()?;
    fs::create_dir_all(root.join("projet/.git"))?;
    fs::create_dir_all(root.join("projet/src"))?;
    let file = root.join("projet/src/main.rs");
    fs::write(&file, "fn main() {}")?;
    let action = Action::Move {
        identity: FileIdentity::of(&fs::symlink_metadata(&file)?),
        from: file,
        to: root.join("Autres/main.rs"),
    };

    let review = judge(
        &root,
        &rules,
        &NoCloud,
        action,
        Origin::Cli,
        Consent::Validated,
    );

    assert!(review.approved.actions().is_empty());
    assert!(matches!(
        review.refused[0].reason,
        PolicyReason::Forbidden(_, ForbiddenReason::GitRepository)
    ));
    Ok(())
}

#[test]
fn an_mcp_client_never_gets_an_approval() -> TestResult {
    let (_dir, root, rules) = sandbox()?;
    let file = root.join("a.txt");
    fs::write(&file, "a")?;
    let action = Action::Move {
        identity: FileIdentity::of(&fs::symlink_metadata(&file)?),
        from: file,
        to: root.join("Documents/a.txt"),
    };

    let review = judge(
        &root,
        &rules,
        &NoCloud,
        action,
        Origin::Mcp,
        Consent::ValidatedTwice,
    );

    assert_eq!(review.refused[0].reason, PolicyReason::FromMcp);
    Ok(())
}

#[test]
fn nothing_is_approved_without_a_validated_preview() -> TestResult {
    let (_dir, root, rules) = sandbox()?;
    let file = root.join("a.txt");
    fs::write(&file, "a")?;
    let action = Action::Move {
        identity: FileIdentity::of(&fs::symlink_metadata(&file)?),
        from: file,
        to: root.join("Documents/a.txt"),
    };

    let review = judge(&root, &rules, &NoCloud, action, Origin::User, Consent::None);

    assert_eq!(review.refused[0].reason, PolicyReason::NotValidated);
    Ok(())
}

/// Cloud simulé : désigne les chemins « non téléchargés ».
struct FakeCloud(RefCell<Vec<PathBuf>>);

impl CloudSync for FakeCloud {
    fn state(&self, path: &Path) -> CloudState {
        if self.0.borrow().iter().any(|p| p == path) {
            CloudState::NotDownloaded
        } else {
            CloudState::Local
        }
    }
}

#[test]
fn a_cloud_file_that_is_not_downloaded_is_left_alone() -> TestResult {
    let (_dir, root, rules) = sandbox()?;
    let file = root.join("rapport.pdf");
    fs::write(&file, "")?;
    let cloud = FakeCloud(RefCell::new(vec![file.clone()]));
    let action = Action::Move {
        identity: FileIdentity::of(&fs::symlink_metadata(&file)?),
        from: file,
        to: root.join("Documents/rapport.pdf"),
    };

    let review = judge(
        &root,
        &rules,
        &cloud,
        action,
        Origin::User,
        Consent::Validated,
    );

    assert!(matches!(
        review.refused[0].reason,
        PolicyReason::Cloud(_, CloudState::NotDownloaded)
    ));
    Ok(())
}

// Un dossier vide ne contient aucun travail : il peut aller à la corbeille tout de suite ;
// un dossier récent qui contient un fichier, non.
#[test]
fn an_empty_folder_can_be_trashed_at_once_but_not_a_recent_full_one() -> TestResult {
    let (_dir, root, rules) = sandbox()?;
    fs::create_dir_all(root.join("Vide/sous-dossier"))?;
    fs::write(root.join("Vide/.DS_Store"), "")?;
    fs::create_dir_all(root.join("Récent"))?;
    fs::write(root.join("Récent/brouillon.txt"), "travail du jour")?;
    let trash = |name: &str| Action::Trash {
        path: root.join(name),
        identity: None,
    };

    let empty = judge(
        &root,
        &rules,
        &NoCloud,
        trash("Vide"),
        Origin::User,
        Consent::Validated,
    );
    assert_eq!(empty.approved.actions().len(), 1, "{:?}", empty.refused);

    let full = judge(
        &root,
        &rules,
        &NoCloud,
        trash("Récent"),
        Origin::User,
        Consent::Validated,
    );
    assert!(full.approved.actions().is_empty());
    assert!(matches!(
        full.refused[0].reason,
        PolicyReason::RecentlyModified { .. }
    ));
    Ok(())
}
