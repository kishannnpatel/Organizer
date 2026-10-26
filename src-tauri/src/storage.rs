//! « Données système » : macOS range sous ce nom des dizaines de gigaoctets sans les détailler.
//! Organizer mesure, en lecture seule, les emplacements connus de ton dossier personnel et dit
//! comment les réduire avec les outils prévus pour (jamais en les vidant lui-même : c'est la
//! Bibliothèque, une zone intouchable).

use std::path::Path;

use organizer_core::analysis;
use serde::Serialize;

use crate::{AppState, resolve_root};

/// Un emplacement connu : identifiant, nom, chemin depuis le dossier personnel, conseil.
const PLACES: [(&str, &str, &str, &str); 12] = [
    (
        "caches",
        "Caches des applications",
        "Library/Caches",
        "Les applications et macOS les recréent et les vident d'eux-mêmes quand la place manque.",
    ),
    (
        "ios",
        "Sauvegardes d'iPhone et d'iPad",
        "Library/Application Support/MobileSync/Backup",
        "Finder › ton appareil › Gérer les sauvegardes : celles des anciens appareils peuvent partir.",
    ),
    (
        "derived",
        "Xcode : fichiers de compilation",
        "Library/Developer/Xcode/DerivedData",
        "Recréés à la prochaine compilation ; Xcode › Réglages › Emplacements montre le dossier.",
    ),
    (
        "devicesupport",
        "Xcode : prise en charge des appareils",
        "Library/Developer/Xcode/iOS DeviceSupport",
        "Symboles des versions d'iOS déjà branchées ; les anciennes ne servent plus.",
    ),
    (
        "simulators",
        "Xcode : simulateurs",
        "Library/Developer/CoreSimulator",
        "Xcode › Window › Devices and Simulators, ou « xcrun simctl delete unavailable ».",
    ),
    (
        "mail",
        "Mail et pièces jointes",
        "Library/Mail",
        "Gardés par Mail ; les pièces jointes se retrouvent aussi dans les messages.",
    ),
    (
        "messages",
        "Messages et pièces jointes",
        "Library/Messages",
        "Réglages Système › Général › Stockage › Messages.",
    ),
    (
        "trash",
        "Corbeille",
        ".Trash",
        "Organizer ne la vide jamais : c'est toi qui décides, depuis le Finder.",
    ),
    (
        "npm",
        "Cache de npm",
        ".npm",
        "« npm cache clean --force » le vide ; npm le recrée au besoin.",
    ),
    (
        "cache",
        "Caches d'outils (pip, Hugging Face…)",
        ".cache",
        "Recréés par les outils au besoin.",
    ),
    (
        "gradle",
        "Caches de Gradle (Android Studio)",
        ".gradle",
        "Recréés à la prochaine compilation.",
    ),
    (
        "cargo",
        "Crates Rust téléchargées",
        ".cargo/registry",
        "Recréées à la prochaine compilation.",
    ),
];

#[derive(Debug, Serialize)]
pub struct SystemPlace {
    id: &'static str,
    label: &'static str,
    /// « ~/Library/Caches ».
    path: String,
    /// Place mesurée ; absente si macOS refuse l'accès.
    bytes: Option<u64>,
    files: Option<u64>,
    /// Faux si la mesure a été arrêtée avant la fin (taille minimale).
    complete: bool,
    advice: &'static str,
}

#[derive(Debug, Serialize)]
pub struct SystemDataDto {
    places: Vec<SystemPlace>,
    /// Instantanés locaux de Time Machine (macOS ne donne pas leur taille sans droits root).
    snapshots: Option<usize>,
}

/// Mesure les emplacements connus qui existent, en parallèle, 40 secondes au plus.
#[tauri::command(async)]
pub fn system_data(state: tauri::State<'_, AppState>) -> Result<SystemDataDto, String> {
    let home = resolve_root(&state, "~")?;
    Ok(SystemDataDto {
        places: measure_places(&home, std::time::Duration::from_secs(40)),
        snapshots: organizer_os::backup::local_snapshots(),
    })
}

pub(crate) fn measure_places(home: &Path, budget: std::time::Duration) -> Vec<SystemPlace> {
    let deadline = std::time::Instant::now() + budget;
    let mut places: Vec<SystemPlace> = std::thread::scope(|scope| {
        let handles: Vec<_> = PLACES
            .iter()
            .filter(|(_, _, rel, _)| std::fs::symlink_metadata(home.join(rel)).is_ok())
            .map(|&(id, label, rel, advice)| {
                scope.spawn(move || {
                    let measured = analysis::measure_tree(&home.join(rel), Some(deadline)).ok();
                    SystemPlace {
                        id,
                        label,
                        path: format!("~/{rel}"),
                        bytes: measured.map(|m| m.0),
                        files: measured.map(|m| m.1),
                        complete: measured.is_none_or(|m| m.2),
                        advice,
                    }
                })
            })
            .collect();
        handles.into_iter().filter_map(|h| h.join().ok()).collect()
    });
    places.sort_by_key(|p| std::cmp::Reverse(p.bytes.unwrap_or(0)));
    places
}

#[cfg(test)]
mod tests {
    use super::*;

    // Seuls les emplacements qui existent sont listés, mesurés pour de vrai.
    #[test]
    fn known_places_are_measured_when_they_exist() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let home = dir.path().canonicalize()?;
        std::fs::create_dir_all(home.join("Library/Caches/com.exemple"))?;
        std::fs::write(home.join("Library/Caches/com.exemple/a"), vec![0u8; 10_000])?;
        std::fs::create_dir_all(home.join(".npm"))?;
        let places = measure_places(&home, std::time::Duration::from_secs(10));
        let ids: Vec<&str> = places.iter().map(|p| p.id).collect();
        assert_eq!(ids, vec!["caches", "npm"]);
        assert!(places[0].bytes.is_some_and(|b| b >= 10_000));
        assert_eq!(places[0].files, Some(1));
        assert_eq!(places[0].path, "~/Library/Caches");
        Ok(())
    }
}
