//! Identité d'un fichier, pour vérifier juste avant d'agir que c'est bien celui de l'aperçu
//! (docs/THREATS.md F2) et, après un crash, que deux chemins désignent le même fichier.

use std::fs::Metadata;
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

/// Empreinte légère d'un fichier : taille, date de modification et, sous Unix, l'inode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileIdentity {
    pub size: u64,
    /// Date de modification depuis l'époque Unix : (secondes, nanosecondes).
    pub modified: Option<(u64, u32)>,
    /// (périphérique, inode) sous Unix ; absent ailleurs.
    pub inode: Option<(u64, u64)>,
}

impl FileIdentity {
    /// Identité tirée des métadonnées (obtenues sans suivre les liens).
    pub fn of(meta: &Metadata) -> Self {
        let modified = meta
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|elapsed| (elapsed.as_secs(), elapsed.subsec_nanos()));
        FileIdentity {
            size: meta.len(),
            modified,
            inode: inode(meta),
        }
    }

    /// Même fichier physique ? Sous Unix l'inode tranche ; ailleurs (Windows, pas d'identifiant
    /// de fichier dans `std` stable), seules taille et date peuvent être comparées : un
    /// fichier modifié après le rangement n'y est donc plus reconnu (limite documentée).
    pub fn same_file_as(&self, other: &FileIdentity) -> bool {
        match (self.inode, other.inode) {
            (Some(a), Some(b)) => a == b,
            _ => self.size == other.size && self.modified == other.modified,
        }
    }
}

#[cfg(unix)]
fn inode(meta: &Metadata) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    Some((meta.dev(), meta.ino()))
}

#[cfg(not(unix))]
fn inode(_meta: &Metadata) -> Option<(u64, u64)> {
    None
}
