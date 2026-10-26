//! iCloud Drive (macOS) : un élément est-il synchronisé, et télécharger sur ce Mac un fichier
//! resté dans le cloud. `NSFileManager`, sans droits particuliers. Rien n'est jamais retiré
//! du Mac ni du cloud ici. Ailleurs que sur macOS : rien n'est dans iCloud.

use std::path::Path;

/// L'élément est-il dans iCloud Drive (ou dans un dossier synchronisé, comme Bureau et
/// Documents) ?
pub fn in_icloud(path: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::{NSFileManager, NSURL};
        NSURL::from_file_path(path)
            .is_some_and(|url| NSFileManager::defaultManager().isUbiquitousItemAtURL(&url))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        false
    }
}

/// Demande à iCloud de télécharger `path` sur ce Mac (le téléchargement continue en tâche de
/// fond, comme depuis le Finder).
pub fn start_download(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::{NSFileManager, NSURL};
        let url = NSURL::from_file_path(path).ok_or("chemin illisible")?;
        NSFileManager::defaultManager()
            .startDownloadingUbiquitousItemAtURL_error(&url)
            .map_err(|e| e.localizedDescription().to_string())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        Err("iCloud n'est disponible que sur macOS".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_temporary_file_is_not_in_icloud() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "a")?;
        assert!(!in_icloud(&file));
        Ok(())
    }
}
