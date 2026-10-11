//! Vérification des sauvegardes (SPEC-photo §2.8, P15) : pour chaque original d'une séance,
//! existe-t-il un fichier **identique** (même taille, puis même empreinte BLAKE3) dans l'un
//! des emplacements de sauvegarde déclarés (disque externe, NAS, dossier synchronisé) ?
//! Tout est seulement lu ; un fichier resté dans le cloud n'est pas lu (le lire le
//! téléchargerait) : il compte comme « non vérifiable ».

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::cloud::{CloudState, CloudSync};
use crate::exec;
use crate::forbidden::ForbiddenRules;

/// Bilan d'une séance.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BackupReport {
    pub total: usize,
    /// Originaux retrouvés, identiques, dans au moins une sauvegarde.
    pub backed_up: usize,
    /// Originaux qui n'existent qu'ici.
    pub only_here: Vec<PathBuf>,
    /// Copies possibles restées dans le cloud, non lues.
    pub unverifiable: usize,
    /// Faux si l'échéance a coupé la recherche (grand disque, NAS lent).
    pub complete: bool,
}

impl BackupReport {
    /// Vrai si la séance n'existe qu'à un seul endroit (aucun original sauvegardé ailleurs).
    pub fn single_copy(&self) -> bool {
        self.total > 0 && self.backed_up == 0
    }
}

/// Fichiers des sauvegardes, rangés par taille (seuls ceux de même taille seront lus).
fn index_by_size(
    backups: &[PathBuf],
    rules: &ForbiddenRules,
    deadline: Instant,
) -> (BTreeMap<u64, Vec<PathBuf>>, bool) {
    let mut sizes: BTreeMap<u64, Vec<PathBuf>> = BTreeMap::new();
    for root in backups {
        let walker = walkdir::WalkDir::new(root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| e.depth() == 0 || !e.file_name().to_string_lossy().starts_with('.'));
        for entry in walker {
            if Instant::now() > deadline {
                return (sizes, false);
            }
            let Ok(entry) = entry else { continue };
            if !entry.file_type().is_file()
                || rules.check(&entry.path().to_string_lossy()).is_some()
            {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                sizes.entry(meta.len()).or_default().push(entry.into_path());
            }
        }
    }
    (sizes, true)
}

/// Vérifie les originaux `files` (chemin, taille) d'une séance contre les sauvegardes.
pub fn check(
    files: &[(PathBuf, u64)],
    backups: &[PathBuf],
    rules: &ForbiddenRules,
    cloud: &dyn CloudSync,
    deadline: Instant,
) -> BackupReport {
    let (by_size, mut complete) = index_by_size(backups, rules, deadline);
    let mut report = BackupReport {
        total: files.len(),
        ..BackupReport::default()
    };
    let mut hashes: BTreeMap<PathBuf, String> = BTreeMap::new();
    for (path, size) in files {
        let candidates: Vec<&PathBuf> = by_size
            .get(size)
            .map(|c| c.iter().filter(|c| !same_file(c, path)).collect())
            .unwrap_or_default();
        if candidates.is_empty() {
            report.only_here.push(path.clone());
            continue;
        }
        if Instant::now() > deadline {
            complete = false;
            report.only_here.push(path.clone());
            continue;
        }
        let Ok(original) = exec::file_hash(path) else {
            report.only_here.push(path.clone());
            continue;
        };
        let mut found = false;
        let mut cloudy = false;
        for candidate in candidates {
            if cloud.state(candidate) != CloudState::Local {
                cloudy = true;
                continue;
            }
            let hash = match hashes.get(candidate) {
                Some(hash) => hash.clone(),
                None => match exec::file_hash(candidate) {
                    Ok(hash) => {
                        hashes.insert(candidate.clone(), hash.clone());
                        hash
                    }
                    Err(_) => continue,
                },
            };
            if hash == original {
                found = true;
                break;
            }
        }
        if found {
            report.backed_up += 1;
        } else {
            if cloudy {
                report.unverifiable += 1;
            }
            report.only_here.push(path.clone());
        }
    }
    report.complete = complete;
    report
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}
