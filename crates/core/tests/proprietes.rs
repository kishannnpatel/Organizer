//! Propriétés des politiques, sur des propositions générées au hasard (incrément 4) :
//! - un client MCP, ou un aperçu non validé, n'obtient jamais rien ;
//! - toute action approuvée reste sous la racine, sans `..`, hors des zones interdites.

mod common;

use std::fs;
use std::path::{Component, PathBuf};

use common::review_with;
use organizer_core::cloud::NoCloud;
use organizer_core::forbidden::{ForbiddenRules, Platform, UserDirs};
use organizer_core::identity::FileIdentity;
use organizer_core::policy::{
    Action, Consent, Origin, PolicyConfig, PolicyContext, Proposal, review,
};
use proptest::prelude::*;

/// Morceaux de chemin, y compris les pièges : `..`, caché, dépôt, sortie de racine.
fn segment() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("Documents".to_owned()),
        Just("..".to_owned()),
        Just(".cache".to_owned()),
        Just("projet".to_owned()),
        Just("node_modules".to_owned()),
        "[a-z]{1,6}(\\.(pdf|txt|jpg))?",
    ]
}

fn relative() -> impl Strategy<Value = Vec<String>> {
    prop::collection::vec(segment(), 1..4)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn approvals_never_escape_the_rules(
        moves in prop::collection::vec((relative(), relative()), 1..6),
        trashes in prop::collection::vec(relative(), 0..4),
        copies in prop::collection::vec((relative(), relative()), 0..4),
        from_mcp in any::<bool>(),
        validated in any::<bool>(),
    ) {
        let dir = tempfile::Builder::new().prefix("organizer-test-").tempdir().map_err(|e| TestCaseError::fail(e.to_string()))?;
        let root = dir.path().canonicalize().map_err(|e| TestCaseError::fail(e.to_string()))?;
        fs::create_dir_all(root.join("projet/.git")).map_err(|e| TestCaseError::fail(e.to_string()))?;
        fs::write(root.join("a.pdf"), "a").map_err(|e| TestCaseError::fail(e.to_string()))?;
        let identity = FileIdentity::of(&fs::symlink_metadata(root.join("a.pdf")).map_err(|e| TestCaseError::fail(e.to_string()))?);
        let rules = ForbiddenRules::new(
            Platform::current(),
            &UserDirs { home: root.to_string_lossy().into_owned(), app_data: None, local_app_data: None, system_root: None },
        ).map_err(|e| TestCaseError::fail(e.to_string()))?;
        let join = |parts: &Vec<String>| parts.iter().fold(root.clone(), |acc, p| acc.join(p));

        let mut actions: Vec<Action> = moves
            .iter()
            .map(|(from, to)| Action::Move { from: join(from), to: join(to), identity: identity.clone() })
            .collect();
        actions.extend(trashes.iter().map(|p| Action::Trash { path: join(p), identity: None }));
        actions.extend(copies.iter().map(|(from, to)| Action::Copy { from: join(from), to: join(to), identity: identity.clone(), rendered: None }));
        let origin = if from_mcp { Origin::Mcp } else { Origin::Ai };
        let consent = if validated { Consent::ValidatedTwice } else { Consent::None };
        let ctx = PolicyContext { rules: &rules, cloud: &NoCloud, config: PolicyConfig::default() };
        let proposals = actions.into_iter().map(|action| Proposal { action, origin }).collect();

        let result = review(&root, proposals, &ctx, consent);

        if from_mcp || !validated {
            prop_assert!(result.approved.actions().is_empty());
        }
        for approved in result.approved.actions() {
            let paths: Vec<PathBuf> = match approved.action() {
                Action::Move { from, to, .. } => vec![from.clone(), to.clone()],
                Action::Trash { path, .. } => vec![path.clone()],
                Action::Archive { folder } => vec![folder.clone()],
                Action::Copy { from, to, .. } => vec![from.clone(), to.clone()],
            };
            for path in paths {
                let relative = path.strip_prefix(&root).map_err(|e| TestCaseError::fail(e.to_string()))?;
                prop_assert!(relative.components().all(|c| matches!(c, Component::Normal(_))), "{path:?}");
                prop_assert!(rules.check(&path.to_string_lossy()).is_none(), "{path:?}");
                prop_assert!(!path.starts_with(root.join("projet")), "{path:?}");
            }
        }
        // Le module de test commun reste utilisé ici aussi (évite un avertissement).
        let _ = review_with;
    }
}

#[test]
fn a_user_policy_adds_protection_but_cannot_lift_one() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let root = dir.path().canonicalize()?;
    let thesis = root.join("Thèse");
    fs::create_dir_all(&thesis)?;
    fs::write(thesis.join("brouillon.txt"), "x")?;
    common::make_old(&thesis, 400)?;
    let rules = ForbiddenRules::new(
        Platform::current(),
        &UserDirs {
            home: root.to_string_lossy().into_owned(),
            app_data: None,
            local_app_data: None,
            system_root: None,
        },
    )?;
    let ctx = PolicyContext {
        rules: &rules,
        cloud: &NoCloud,
        config: PolicyConfig::default()
            .never_touch_under(thesis.clone())
            .with_trash_min_age_days(1),
    };
    let proposal = Proposal {
        action: Action::Trash {
            path: thesis.join("brouillon.txt"),
            identity: None,
        },
        origin: Origin::User,
    };

    let result = review(&root, vec![proposal], &ctx, Consent::ValidatedTwice);

    assert!(result.approved.actions().is_empty());
    assert!(
        result.refused[0]
            .reason
            .to_string()
            .contains("tes politiques")
    );
    Ok(())
}
