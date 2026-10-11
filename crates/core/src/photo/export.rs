//! Export de la sélection (SPEC-photo §2.7, P14) : **copies** des photos gardées (ou à partir
//! de N étoiles) vers un dossier de livraison, jamais par-dessus un fichier existant, chaque
//! copie relue. Option : retirer la position GPS des copies JPEG. Les originaux ne bougent pas.

use std::path::{Path, PathBuf};

use crate::exec::{self, Copied};
use crate::forbidden::ForbiddenRules;

use super::cull::{Choice, Mark, Shot};
use super::gps;
use super::import::{Kind, kind_of};

/// Ce qui part à la livraison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selection {
    /// Les photos gardées (`P`).
    Kept,
    /// Les photos d'au moins N étoiles (rejetées exclues).
    MinStars(u8),
}

/// Fichiers à exporter : tous les fichiers (RAW, JPEG, vidéo) des photos choisies.
pub fn select(
    shots: &[Shot],
    mark_of: impl Fn(&Path) -> Mark,
    selection: Selection,
) -> Vec<PathBuf> {
    shots
        .iter()
        .filter(|shot| {
            let mark = mark_of(&shot.main.path);
            match selection {
                Selection::Kept => mark.choice == Choice::Keep,
                Selection::MinStars(n) => mark.choice != Choice::Reject && mark.stars >= n.max(1),
            }
        })
        .flat_map(|shot| shot.members.clone())
        .collect()
}

/// Bilan d'un export.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExportReport {
    pub copied: usize,
    /// Copies JPEG dont la position GPS a été retirée.
    pub gps_removed: usize,
    /// Fichiers copiés tels quels alors que le retrait du GPS était demandé (RAW, HEIC,
    /// vidéos : le retrait n'est fait que sur les JPEG).
    pub gps_kept: Vec<PathBuf>,
    pub errors: Vec<(PathBuf, String)>,
}

fn is_jpeg(path: &Path) -> bool {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .is_some_and(|e| e == "jpg" || e == "jpeg")
}

/// Copie `files` dans `dest`. Avec `strip_gps`, chaque copie JPEG perd sa position GPS.
pub fn run(
    files: &[PathBuf],
    dest: &Path,
    strip_gps: bool,
    rules: &ForbiddenRules,
) -> ExportReport {
    let mut report = ExportReport::default();
    for file in files {
        let name = file
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let outcome: Result<(), String> = if strip_gps && is_jpeg(file) {
            std::fs::read(file)
                .map_err(|e| e.to_string())
                .and_then(|bytes| gps::strip_gps_jpeg(&bytes))
                .and_then(|(bytes, had)| {
                    exec::write_new_verified(dest, &name, &bytes, rules)
                        .map_err(|e| e.to_string())?;
                    report.gps_removed += usize::from(had);
                    Ok(())
                })
        } else {
            if strip_gps && matches!(kind_of(file), Some(Kind::Raw | Kind::Image | Kind::Video)) {
                report.gps_kept.push(file.clone());
            }
            exec::file_hash(file)
                .map_err(|e| e.to_string())
                .and_then(|hash| {
                    exec::copy_verified(file, dest, &name, &hash, rules).map_err(|e| e.to_string())
                })
                .map(|copied| {
                    if let Copied::AlreadyThere { .. } = copied {
                        // Une copie identique est déjà livrée : rien à refaire.
                    }
                })
        };
        match outcome {
            Ok(()) => report.copied += 1,
            Err(error) => report.errors.push((file.clone(), error)),
        }
    }
    report
}
