//! iCloud sur ce Mac : ce qui n'est que dans le cloud (sans réseau, ça ne s'ouvre pas), et le
//! téléchargement à la demande avant un trajet. Rien n'est jamais retiré, ni du Mac ni du
//! cloud.

use std::path::{Path, PathBuf};

use organizer_core::analysis;
use organizer_core::cloud::{CloudState, CloudSync};
use organizer_os::NativeCloud;
use serde::Serialize;

use crate::{AppState, Item, SUGGESTION_BUDGET, relative, resolve_root};

/// Un fichier resté dans le cloud.
#[derive(Debug, Serialize)]
pub struct CloudFile {
    /// Chemin complet.
    path: String,
    /// Chemin affiché (« iCloud Drive/Cours/chapitre1.pdf », « Documents/… »).
    shown: String,
    size: u64,
}

#[derive(Debug, Serialize)]
pub struct CloudDto {
    /// Où la recherche a regardé, en clair.
    places: Vec<String>,
    files: Vec<CloudFile>,
    bytes: u64,
    complete: bool,
}

/// iCloud Drive et les dossiers habituels synchronisés : (chemin, nom affiché).
fn icloud_places(home: &Path) -> Vec<(PathBuf, String)> {
    let mut places = Vec::new();
    let drive = home.join("Library/Mobile Documents/com~apple~CloudDocs");
    if drive.is_dir() {
        places.push((drive, "iCloud Drive".to_owned()));
    }
    places.extend(
        analysis::usual_folders(home)
            .into_iter()
            .filter(|p| organizer_os::icloud::in_icloud(p))
            .map(|p| {
                let name = relative(home, &p);
                (p, name)
            }),
    );
    places
}

fn shown(places: &[(PathBuf, String)], path: &Path) -> String {
    places
        .iter()
        .find_map(|(root, name)| {
            let rest = path.strip_prefix(root).ok()?;
            Some(format!("{name}/{}", rest.to_string_lossy()))
        })
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// Fichiers restés dans iCloud (sans données sur ce Mac). Lecture seule.
#[tauri::command(async)]
pub fn icloud_status(state: tauri::State<'_, AppState>) -> Result<CloudDto, String> {
    let home = resolve_root(&state, "~")?;
    let places = icloud_places(&home);
    let roots: Vec<PathBuf> = places.iter().map(|(p, _)| p.clone()).collect();
    let (found, complete) = analysis::cloud_only(
        &roots,
        &NativeCloud,
        Some(std::time::Instant::now() + SUGGESTION_BUDGET),
    );
    Ok(CloudDto {
        places: places.iter().map(|(_, name)| name.clone()).collect(),
        bytes: found.iter().map(|(_, size)| size).sum(),
        files: found
            .iter()
            .map(|(path, size)| CloudFile {
                path: path.to_string_lossy().into_owned(),
                shown: shown(&places, path),
                size: *size,
            })
            .collect(),
        complete,
    })
}

#[derive(Debug, Serialize)]
pub struct DownloadDto {
    started: Vec<Item>,
    failed: Vec<Item>,
}

/// Demande à iCloud de télécharger ces fichiers sur ce Mac. Seuls des fichiers d'iCloud Drive
/// ou d'un dossier habituel synchronisé, et vraiment restés dans le cloud, sont acceptés.
#[tauri::command(async)]
pub fn icloud_download(
    state: tauri::State<'_, AppState>,
    paths: Vec<String>,
) -> Result<DownloadDto, String> {
    let home = resolve_root(&state, "~")?;
    let places = icloud_places(&home);
    Ok(download(
        &places,
        &NativeCloud,
        &paths,
        &organizer_os::icloud::start_download,
    ))
}

pub(crate) fn download(
    places: &[(PathBuf, String)],
    cloud: &dyn CloudSync,
    paths: &[String],
    start: &dyn Fn(&Path) -> Result<(), String>,
) -> DownloadDto {
    let mut out = DownloadDto {
        started: Vec::new(),
        failed: Vec::new(),
    };
    for raw in paths {
        let path = PathBuf::from(raw);
        let inside = path.is_absolute()
            && path
                .components()
                .all(|c| !matches!(c, std::path::Component::ParentDir))
            && places.iter().any(|(root, _)| path.starts_with(root));
        let result = if !inside {
            Err("hors d'iCloud Drive".to_owned())
        } else if cloud.state(&path) != CloudState::NotDownloaded {
            Err("déjà sur ce Mac".to_owned())
        } else {
            start(&path)
        };
        let item = |detail: String| Item {
            path: shown(places, &path),
            detail,
        };
        match result {
            Ok(()) => out.started.push(item("téléchargement demandé".into())),
            Err(error) => out.failed.push(item(error)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    struct AllInCloud;

    impl CloudSync for AllInCloud {
        fn state(&self, path: &Path) -> CloudState {
            if path.to_string_lossy().contains("local") {
                CloudState::Local
            } else {
                CloudState::NotDownloaded
            }
        }
    }

    // Seuls des fichiers d'iCloud Drive, vraiment restés dans le cloud, sont téléchargés.
    #[test]
    fn only_cloud_files_inside_icloud_are_downloaded() {
        let places = vec![(PathBuf::from("/k/iCloud"), "iCloud Drive".to_owned())];
        let asked = std::cell::RefCell::new(Vec::new());
        let start = |p: &Path| -> Result<(), String> {
            asked.borrow_mut().push(p.to_path_buf());
            Ok(())
        };
        let dto = download(
            &places,
            &AllInCloud,
            &[
                "/k/iCloud/Cours/chapitre1.pdf".into(),
                "/k/iCloud/local.pdf".into(),
                "/k/Documents/ailleurs.pdf".into(),
                "/k/iCloud/../Documents/x.pdf".into(),
            ],
            &start,
        );
        assert_eq!(
            *asked.borrow(),
            vec![PathBuf::from("/k/iCloud/Cours/chapitre1.pdf")]
        );
        assert_eq!(dto.started.len(), 1);
        assert_eq!(dto.started[0].path, "iCloud Drive/Cours/chapitre1.pdf");
        assert_eq!(dto.failed.len(), 3);
    }
}
