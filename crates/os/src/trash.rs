//! Corbeille native. Jamais de suppression définitive, jamais de vidage de la corbeille.
//!
//! - macOS : `NSFileManager` (`trashItemAtURL` rend l'emplacement exact ; `moveItemAtURL`
//!   n'écrase jamais).
//! - Linux : crate `trash` (freedesktop), **sur le même volume que la corbeille personnelle
//!   seulement** : sinon la crate se replie sur copie + suppression, refusé ici.
//! - Windows : désactivée jusqu'au bloc W (PLAN §5) — sur clé USB ou partage réseau, le
//!   Shell peut supprimer définitivement au lieu de mettre à la corbeille.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use organizer_core::trash::{RestoreError, Trash, TrashedItem};

/// La corbeille du système courant.
#[derive(Debug, Default, Clone, Copy)]
pub struct NativeTrash;

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

#[cfg(target_os = "macos")]
mod platform {
    use std::path::{Path, PathBuf};

    use objc2::rc::Retained;
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    use organizer_core::identity::FileIdentity;
    use organizer_core::trash::{RestoreError, TrashedItem};

    fn url(path: &Path) -> Result<Retained<NSURL>, String> {
        let path = path.to_str().ok_or("nom non UTF-8")?;
        Ok(NSURL::fileURLWithPath(&NSString::from_str(path)))
    }

    /// Emplacement exact dans la corbeille ; pas d'identifiant propre à l'OS.
    pub fn trash(path: &Path) -> Result<(Option<PathBuf>, Option<String>), String> {
        let source = url(path)?;
        let mut resulting: Option<Retained<NSURL>> = None;
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&source, Some(&mut resulting))
            .map_err(|error| error.localizedDescription().to_string())?;
        let in_trash = resulting
            .and_then(|url| url.path())
            .map(|path| PathBuf::from(path.to_string()));
        Ok((in_trash, None))
    }

    pub fn restore(item: &TrashedItem) -> Result<(), RestoreError> {
        let in_trash = item
            .in_trash
            .as_deref()
            .ok_or_else(|| RestoreError::Gone("emplacement dans la corbeille inconnu".into()))?;
        let meta = std::fs::symlink_metadata(in_trash)
            .map_err(|error| RestoreError::Gone(error.to_string()))?;
        // Corbeille vidée puis nom réutilisé : ce n'est plus notre élément.
        let same = item
            .identity
            .as_ref()
            .is_some_and(|identity| FileIdentity::of(&meta).inode == identity.inode);
        if !same {
            return Err(RestoreError::Gone(
                "l'élément trouvé dans la corbeille n'est pas celui qui a été jeté".into(),
            ));
        }
        let from = url(in_trash).map_err(RestoreError::Other)?;
        let to = url(&item.original).map_err(RestoreError::Other)?;
        NSFileManager::defaultManager()
            .moveItemAtURL_toURL_error(&from, &to)
            .map_err(|error| RestoreError::Other(error.localizedDescription().to_string()))
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::os::unix::fs::MetadataExt;
    use std::path::{Path, PathBuf};

    use organizer_core::trash::{RestoreError, TrashedItem};

    /// Dossier de données de l'utilisateur, qui contient la corbeille personnelle.
    fn data_home() -> Option<PathBuf> {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
            })
    }

    /// Périphérique du premier dossier existant sur le chemin.
    fn device(path: &Path) -> Option<u64> {
        path.ancestors()
            .find_map(|ancestor| std::fs::metadata(ancestor).ok())
            .map(|meta| meta.dev())
    }

    pub fn trash(path: &Path) -> Result<(Option<PathBuf>, Option<String>), String> {
        let item_device = std::fs::symlink_metadata(path)
            .map_err(|error| error.to_string())?
            .dev();
        if data_home().and_then(|home| device(&home)) != Some(item_device) {
            return Err(
                "autre volume que la corbeille personnelle : non pris en charge pour l'instant"
                    .into(),
            );
        }
        let before = i64::try_from(super::now_unix())
            .unwrap_or(i64::MAX)
            .saturating_sub(2);
        trash::delete(path).map_err(|error| error.to_string())?;
        // L'identifiant de l'élément (son fichier .trashinfo) permet de restaurer exactement
        // celui-là, et confirme qu'il est bien arrivé dans la corbeille.
        let id = trash::os_limited::list()
            .map_err(|error| error.to_string())?
            .into_iter()
            .filter(|item| item.original_path() == path && item.time_deleted >= before)
            .max_by_key(|item| item.time_deleted)
            .map(|item| item.id.to_string_lossy().into_owned());
        Ok((None, id))
    }

    pub fn restore(item: &TrashedItem) -> Result<(), RestoreError> {
        let id = item
            .os_id
            .as_deref()
            .ok_or_else(|| RestoreError::Gone("identifiant dans la corbeille inconnu".into()))?;
        let found = trash::os_limited::list()
            .map_err(|error| RestoreError::Other(error.to_string()))?
            .into_iter()
            .find(|candidate| candidate.id.to_string_lossy() == id)
            .ok_or_else(|| RestoreError::Gone("plus dans la corbeille".into()))?;
        trash::os_limited::restore_all([found]).map_err(|error| match error {
            trash::Error::RestoreCollision { .. } => RestoreError::Occupied,
            other => RestoreError::Other(other.to_string()),
        })
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
mod platform {
    use std::path::{Path, PathBuf};

    use organizer_core::trash::{RestoreError, TrashedItem};

    const DISABLED: &str = "corbeille de ce système non prise en charge pour l'instant";

    pub fn trash(_path: &Path) -> Result<(Option<PathBuf>, Option<String>), String> {
        Err(DISABLED.into())
    }

    pub fn restore(_item: &TrashedItem) -> Result<(), RestoreError> {
        Err(RestoreError::Other(DISABLED.into()))
    }
}

impl Trash for NativeTrash {
    fn trash(&self, path: &Path) -> Result<TrashedItem, String> {
        let at_unix = now_unix();
        let (in_trash, os_id) = platform::trash(path)?;
        Ok(TrashedItem {
            original: path.to_path_buf(),
            in_trash,
            os_id,
            identity: None,
            at_unix,
        })
    }

    fn restore(&self, item: &TrashedItem) -> Result<(), RestoreError> {
        if std::fs::symlink_metadata(&item.original).is_ok() {
            return Err(RestoreError::Occupied);
        }
        platform::restore(item)
    }
}
