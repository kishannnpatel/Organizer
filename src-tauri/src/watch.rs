//! Surveillance des nouveaux fichiers (SPEC §3.4) : un fichier qui arrive dans le dossier
//! surveillé est signalé avec sa destination proposée. Rien n'est déplacé sans accord :
//! le rangement passe ensuite par la commande `act`, donc par les politiques.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use organizer_core::forbidden::ForbiddenRules;
use organizer_core::plan::Category;
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;

/// Suffixes des téléchargements en cours : jamais proposés tant qu'ils ne sont pas finis.
const IN_PROGRESS: [&str; 5] = ["download", "crdownload", "part", "partial", "tmp"];

/// Silence attendu avant de signaler un lot : une rafale d'arrivées donne une seule alerte.
const QUIET: Duration = Duration::from_secs(2);

/// Un fichier arrivé, et où il irait.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct NewFile {
    pub path: String,
    pub to: String,
}

/// Faut-il proposer ce chemin ? Fichiers cachés et téléchargements en cours exclus.
pub fn is_candidate(path: &Path) -> bool {
    let Some(name) = path.file_name().map(|n| n.to_string_lossy()) else {
        return false;
    };
    if name.starts_with('.') {
        return false;
    }
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    !IN_PROGRESS.contains(&extension.as_str())
}

/// Attend un premier chemin, puis tout ce qui arrive jusqu'à `quiet` sans nouveauté.
/// `None` quand la surveillance s'arrête.
pub fn next_batch(rx: &Receiver<PathBuf>, quiet: Duration) -> Option<Vec<PathBuf>> {
    let first = rx.recv().ok()?;
    let mut batch = vec![first];
    while let Ok(path) = rx.recv_timeout(quiet) {
        batch.push(path);
    }
    batch.sort();
    batch.dedup();
    Some(batch)
}

/// Fichiers d'un lot à proposer : ordinaires, directement dans `root`, permis.
pub fn proposals(root: &Path, rules: &ForbiddenRules, batch: &[PathBuf]) -> Vec<NewFile> {
    batch
        .iter()
        .filter(|p| p.parent() == Some(root) && is_candidate(p))
        .filter(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file()))
        .filter(|p| rules.check(&p.to_string_lossy()).is_none())
        .filter_map(|p| {
            let name = p.file_name()?.to_string_lossy().into_owned();
            Some(NewFile {
                to: format!("{}/{name}", Category::of(p).folder_name()),
                path: name,
            })
        })
        .collect()
}

/// Démarre la surveillance de `root` ; elle s'arrête quand le `RecommendedWatcher` rendu est
/// abandonné.
pub fn start(
    app: AppHandle,
    root: PathBuf,
    rules: ForbiddenRules,
) -> notify::Result<RecommendedWatcher> {
    let (tx, rx) = mpsc::channel::<PathBuf>();
    let mut watcher = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
        if let Ok(event) = result {
            for path in event.paths {
                // Le récepteur disparaît quand la surveillance s'arrête : rien à faire.
                if tx.send(path).is_err() {
                    return;
                }
            }
        }
    })?;
    watcher.watch(&root, RecursiveMode::NonRecursive)?;
    std::thread::spawn(move || {
        while let Some(batch) = next_batch(&rx, QUIET) {
            let files = proposals(&root, &rules, &batch);
            if files.is_empty() {
                continue;
            }
            let body = if files.len() == 1 {
                format!("{} → {}", files[0].path, files[0].to)
            } else {
                format!("{} nouveaux fichiers à ranger", files.len())
            };
            if let Err(error) = app.emit("nouveaux-fichiers", &files) {
                eprintln!("organizer : événement non transmis : {error}");
            }
            if let Err(error) = app
                .notification()
                .builder()
                .title("Organizer")
                .body(body)
                .show()
            {
                eprintln!("organizer : notification impossible : {error}");
            }
        }
    });
    Ok(watcher)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Scenario: Téléchargement en cours ignoré
    #[test]
    fn downloads_in_progress_and_hidden_files_are_ignored() {
        assert!(!is_candidate(Path::new("/r/video.mp4.crdownload")));
        assert!(!is_candidate(Path::new("/r/film.part")));
        assert!(!is_candidate(Path::new("/r/a.pdf.download")));
        assert!(!is_candidate(Path::new("/r/.DS_Store")));
        assert!(is_candidate(Path::new("/r/facture-octobre.pdf")));
    }

    // Scenario: Fichiers en rafale
    #[test]
    fn a_burst_becomes_one_batch() {
        let (tx, rx) = mpsc::channel();
        for i in 0..12 {
            let _sent = tx.send(PathBuf::from(format!("/r/f{i}.pdf")));
        }
        drop(tx);
        let batch = next_batch(&rx, Duration::from_millis(50));
        assert_eq!(batch.map(|b| b.len()), Some(12));
        assert_eq!(next_batch(&rx, Duration::from_millis(50)), None);
    }

    // Scenario: Proposition de rangement
    #[test]
    fn a_new_invoice_gets_a_destination() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let root = dir.path().canonicalize()?;
        std::fs::write(root.join("facture-octobre.pdf"), "x")?;
        std::fs::write(root.join("video.mp4.crdownload"), "x")?;
        let rules = ForbiddenRules::new(
            organizer_core::forbidden::Platform::current(),
            &organizer_core::forbidden::UserDirs {
                home: root.to_string_lossy().into_owned(),
                app_data: None,
                local_app_data: None,
                system_root: None,
            },
        )?;
        let batch = vec![
            root.join("facture-octobre.pdf"),
            root.join("video.mp4.crdownload"),
        ];
        assert_eq!(
            proposals(&root, &rules, &batch),
            vec![NewFile {
                path: "facture-octobre.pdf".into(),
                to: "Factures/facture-octobre.pdf".into()
            }]
        );
        Ok(())
    }
}
