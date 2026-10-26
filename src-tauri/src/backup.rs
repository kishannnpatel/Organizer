//! Ce que tu perdrais demain : les fichiers des dossiers habituels qui ne sont ni dans iCloud,
//! ni dans une sauvegarde Time Machine. Lecture seule.

use std::path::Path;

use organizer_core::analysis;
use organizer_core::backup::{self, TimeMachine};
use serde::Serialize;

use crate::{AppState, SUGGESTION_BUDGET, relative, resolve_root, unix};

/// Un fichier qui n'existe que sur ce Mac.
#[derive(Debug, Serialize)]
pub struct RiskFile {
    /// Chemin complet.
    path: String,
    /// Chemin depuis le dossier personnel.
    shown: String,
    modified: u64,
    size: u64,
}

/// Une ligne par dossier habituel : nombre de fichiers et place.
#[derive(Debug, Serialize)]
pub struct RiskFolder {
    name: String,
    count: usize,
    bytes: u64,
}

#[derive(Debug, Serialize)]
pub struct BackupDto {
    /// Disques Time Machine configurés.
    destinations: Vec<String>,
    /// Dernière sauvegarde Time Machine connue (secondes depuis 1970).
    last_backup: Option<u64>,
    /// Dossiers habituels synchronisés avec iCloud.
    in_icloud: Vec<String>,
    /// Nombre et place des fichiers qui n'existent que sur ce Mac.
    count: usize,
    bytes: u64,
    folders: Vec<RiskFolder>,
    /// Les plus récemment modifiés (60 au plus).
    recent: Vec<RiskFile>,
    complete: bool,
}

/// État de la sauvegarde et ce qui serait perdu aujourd'hui.
#[tauri::command(async)]
pub fn backup_status(state: tauri::State<'_, AppState>) -> Result<BackupDto, String> {
    status(&state, organizer_os::backup::time_machine(), &|p: &Path| {
        organizer_native::in_icloud(p) == Some(true)
    })
}

pub(crate) fn status(
    state: &AppState,
    time_machine: TimeMachine,
    in_icloud: &dyn Fn(&Path) -> bool,
) -> Result<BackupDto, String> {
    let home = resolve_root(state, "~")?;
    let roots = analysis::usual_folders(&home);
    let rules = state.rules()?;
    let exposure = backup::exposure(
        &roots,
        &rules,
        time_machine.last_backup,
        in_icloud,
        Some(std::time::Instant::now() + SUGGESTION_BUDGET),
    );
    let mut folders: Vec<RiskFolder> = Vec::new();
    for file in &exposure.files {
        let name = roots
            .iter()
            .find(|r| file.path.starts_with(r))
            .map_or_else(String::new, |r| relative(&home, r));
        match folders.iter_mut().find(|f| f.name == name) {
            Some(folder) => {
                folder.count += 1;
                folder.bytes += file.size;
            }
            None => folders.push(RiskFolder {
                name,
                count: 1,
                bytes: file.size,
            }),
        }
    }
    folders.sort_by_key(|f| std::cmp::Reverse(f.bytes));
    Ok(BackupDto {
        destinations: time_machine.destinations,
        last_backup: time_machine.last_backup.map(unix),
        in_icloud: exposure
            .in_icloud
            .iter()
            .map(|p| relative(&home, p))
            .collect(),
        count: exposure.files.len(),
        bytes: exposure.files.iter().map(|f| f.size).sum(),
        folders,
        recent: exposure
            .files
            .iter()
            .take(60)
            .map(|f| RiskFile {
                path: f.path.to_string_lossy().into_owned(),
                shown: relative(&home, &f.path),
                modified: unix(f.modified),
                size: f.size,
            })
            .collect(),
        complete: exposure.complete,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_time_machine_everything_outside_icloud_is_at_risk()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let home = dir.path().canonicalize()?;
        for folder in ["Documents", "Downloads"] {
            std::fs::create_dir(home.join(folder))?;
        }
        std::fs::write(home.join("Documents/these.docx"), "these")?;
        std::fs::write(home.join("Downloads/rapport.pdf"), "rapport")?;
        let state = crate::tests::test_state(&home)?;
        let documents = home.join("Documents");
        let dto = status(&state, TimeMachine::default(), &|p: &Path| p == documents)?;
        assert!(dto.destinations.is_empty());
        assert_eq!(dto.last_backup, None);
        assert_eq!(dto.in_icloud, vec!["Documents".to_owned()]);
        assert_eq!(dto.count, 1);
        assert_eq!(dto.recent[0].shown, "Downloads/rapport.pdf");
        assert_eq!(dto.folders[0].name, "Downloads");
        Ok(())
    }
}
