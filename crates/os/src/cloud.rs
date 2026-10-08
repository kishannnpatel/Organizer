//! État cloud natif (docs/PLAN.md Q1, option a), lu dans les métadonnées standard :
//! - macOS : drapeau `SF_DATALESS` (fichier iCloud / File Provider sans données locales) ;
//! - Windows : attributs « rappel à l'accès » et « hors ligne » (OneDrive à la demande) ;
//! - Linux : aucune information standard, tout est local.
//!
//! Limite : un fichier présent localement mais en cours d'envoi n'est pas détecté ; le
//! fournisseur cloud gère alors lui-même un déplacement dans le dossier synchronisé.

use std::path::Path;

use organizer_core::cloud::{CloudState, CloudSync};

/// L'état cloud tel que le système l'expose.
#[derive(Debug, Default, Clone, Copy)]
pub struct NativeCloud;

impl CloudSync for NativeCloud {
    fn state(&self, path: &Path) -> CloudState {
        match std::fs::symlink_metadata(path) {
            Ok(meta) if platform::not_downloaded(&meta) => CloudState::NotDownloaded,
            _ => CloudState::Local,
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::os::macos::fs::MetadataExt;

    /// `SF_DATALESS` dans `<sys/stat.h>` (macOS 10.15 et suivants).
    const SF_DATALESS: u32 = 0x4000_0000;

    pub fn not_downloaded(meta: &std::fs::Metadata) -> bool {
        meta.st_flags() & SF_DATALESS != 0
    }
}

#[cfg(windows)]
mod platform {
    use std::os::windows::fs::MetadataExt;

    const FILE_ATTRIBUTE_OFFLINE: u32 = 0x0000_1000;
    const FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x0004_0000;
    const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;

    pub fn not_downloaded(meta: &std::fs::Metadata) -> bool {
        meta.file_attributes()
            & (FILE_ATTRIBUTE_OFFLINE
                | FILE_ATTRIBUTE_RECALL_ON_OPEN
                | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
            != 0
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod platform {
    pub fn not_downloaded(_meta: &std::fs::Metadata) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ordinary_local_file_is_local() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "a")?;
        assert_eq!(NativeCloud.state(&file), CloudState::Local);
        Ok(())
    }
}
