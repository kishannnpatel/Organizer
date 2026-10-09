//! Corbeille de test : un vrai dossier temporaire, qui se comporte comme la corbeille du
//! système (rien n'est supprimé, restauration sans écraser). La vraie corbeille de chaque OS
//! est testée dans `organizer-os`.

// Module partagé par plusieurs fichiers de test : chacun n'en utilise qu'une partie.
#![allow(dead_code)]

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};

use organizer_core::trash::{RestoreError, Trash, TrashedItem};

pub struct DirTrash {
    pub dir: PathBuf,
    counter: Cell<u32>,
    pub broken: bool,
    /// Simule une corbeille vidée entre-temps : `restore` ne retrouve plus rien.
    pub emptied: bool,
}

impl DirTrash {
    pub fn new(dir: &Path) -> Self {
        DirTrash {
            dir: dir.to_path_buf(),
            counter: Cell::new(0),
            broken: false,
            emptied: false,
        }
    }

    /// Nombre d'éléments présents dans la corbeille.
    pub fn len(&self) -> std::io::Result<usize> {
        Ok(fs::read_dir(&self.dir)?.count())
    }
}

impl Trash for DirTrash {
    fn trash(&self, path: &Path) -> Result<TrashedItem, String> {
        if self.broken {
            return Err("corbeille indisponible".into());
        }
        self.counter.set(self.counter.get() + 1);
        let name = path.file_name().ok_or("sans nom")?.to_string_lossy();
        let target = self.dir.join(format!("{}-{name}", self.counter.get()));
        fs::rename(path, &target).map_err(|e| e.to_string())?;
        Ok(TrashedItem {
            original: path.to_path_buf(),
            in_trash: Some(target),
            os_id: None,
            identity: None,
            at_unix: 0,
        })
    }

    fn restore(&self, item: &TrashedItem) -> Result<(), RestoreError> {
        if fs::symlink_metadata(&item.original).is_ok() {
            return Err(RestoreError::Occupied);
        }
        let from = item
            .in_trash
            .as_ref()
            .filter(|_| !self.emptied)
            .ok_or_else(|| RestoreError::Gone("introuvable".into()))?;
        fs::rename(from, &item.original).map_err(|e| RestoreError::Other(e.to_string()))
    }
}

use std::time::{Duration, SystemTime};

use organizer_core::cloud::NoCloud;
use organizer_core::forbidden::ForbiddenRules;
use organizer_core::plan::Plan;
use organizer_core::policy::{
    Action, ApprovedBatch, Consent, Origin, PolicyConfig, PolicyContext, Proposal, Review,
    review_at,
};

/// Revue des politiques avec le consentement donné (cloud : aucun).
pub fn review_with(
    root: &Path,
    rules: &ForbiddenRules,
    actions: Vec<Action>,
    consent: Consent,
) -> Review {
    let ctx = PolicyContext {
        rules,
        cloud: &NoCloud,
        config: PolicyConfig::default(),
    };
    let proposals = actions
        .into_iter()
        .map(|action| Proposal {
            action,
            origin: Origin::User,
        })
        .collect();
    // Jugé deux mois plus tard : sous Linux, la date de création (que `make_old` ne peut pas
    // reculer) rendrait sinon chaque fichier de test « trop récent ». La règle des 30 jours
    // elle-même est testée avec la vraie date dans tests/politiques.rs.
    review_at(
        root,
        proposals,
        &ctx,
        consent,
        SystemTime::now() + Duration::from_secs(60 * 86_400),
    )
}

/// Fait approuver des actions que le test sait conformes aux politiques.
pub fn approve(root: &Path, rules: &ForbiddenRules, actions: Vec<Action>) -> ApprovedBatch {
    let review = review_with(root, rules, actions, Consent::ValidatedTwice);
    assert!(
        review.refused.is_empty(),
        "refus inattendus : {:?}",
        review.refused
    );
    review.approved
}

/// Les déplacements d'un aperçu, approuvés.
pub fn approve_plan(rules: &ForbiddenRules, plan: &Plan) -> ApprovedBatch {
    let actions = Proposal::from_plan(plan, Origin::User)
        .into_iter()
        .map(|p| p.action)
        .collect();
    approve(&plan.root, rules, actions)
}

/// Vieillit un fichier ou un dossier (et tout son contenu) de `days` jours, pour passer la
/// politique « pas de corbeille avant 30 jours ».
pub fn make_old(path: &Path, days: u64) -> std::io::Result<()> {
    let past = SystemTime::now() - Duration::from_secs(days * 86_400);
    let meta = fs::symlink_metadata(path)?;
    if meta.is_dir() {
        for entry in fs::read_dir(path)? {
            make_old(&entry?.path(), days)?;
        }
    }
    // Écriture requise pour changer la date d'un fichier (Windows) ; un dossier s'ouvre
    // en lecture (Unix).
    let handle = if meta.is_dir() {
        fs::File::open(path)?
    } else {
        fs::File::options().write(true).open(path)?
    };
    handle.set_modified(past)
}
