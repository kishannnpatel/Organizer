//! Corbeille du système, vue par le cœur : un trait, une implémentation par OS dans
//! `organizer-os`. L'organisateur ne supprime jamais rien et ne vide jamais la corbeille.

use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::identity::FileIdentity;

/// Un élément mis à la corbeille, avec ce qu'il faut pour le remettre en place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrashedItem {
    /// Emplacement d'origine.
    pub original: PathBuf,
    /// Emplacement dans la corbeille quand l'OS le donne (macOS).
    pub in_trash: Option<PathBuf>,
    /// Identifiant de l'élément dans la corbeille quand l'OS en a un (freedesktop, Windows).
    pub os_id: Option<String>,
    /// Identité de l'élément au moment où il a été jeté, revérifiée avant de le restaurer.
    pub identity: Option<FileIdentity>,
    /// Date de mise à la corbeille (secondes Unix ; 0 si inconnue).
    pub at_unix: u64,
}

/// Pourquoi une restauration n'a pas eu lieu. Rien n'a été écrasé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreError {
    /// L'emplacement d'origine est occupé : on réessaiera quand il sera libre.
    Occupied,
    /// L'élément n'est plus dans la corbeille (vidée, restauré à la main) ou ne peut pas
    /// être identifié avec certitude : il ne sera plus jamais recherché.
    Gone(String),
    Other(String),
}

impl fmt::Display for RestoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RestoreError::Occupied => f.write_str("emplacement d'origine occupé"),
            RestoreError::Gone(why) => write!(f, "plus dans la corbeille : {why}"),
            RestoreError::Other(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for RestoreError {}

/// Corbeille native.
pub trait Trash {
    /// Met `path` (fichier ou dossier) à la corbeille.
    fn trash(&self, path: &Path) -> Result<TrashedItem, String>;

    /// Remet l'élément à son emplacement d'origine, sans jamais rien écraser.
    fn restore(&self, item: &TrashedItem) -> Result<(), RestoreError>;
}
