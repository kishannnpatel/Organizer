//! État de synchronisation cloud d'un fichier (docs/PLAN.md Q1, option a) : seuls les
//! fichiers absents du disque (« à la demande ») ou en cours de transfert sont bloqués.

use std::path::Path;

/// Ce que l'OS dit d'un fichier synchronisé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloudState {
    /// Fichier présent sur le disque (synchronisé ou non).
    Local,
    /// Contenu resté dans le cloud (fichier « à la demande », sans données locales).
    NotDownloaded,
    /// Transfert en cours.
    Transferring,
}

/// Lecture de l'état cloud, implémentée par OS dans `organizer-os`.
pub trait CloudSync {
    /// État de `path` (fichier ou dossier).
    fn state(&self, path: &Path) -> CloudState;
}

/// Pour un système qui n'expose aucun état cloud : tout est local.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoCloud;

impl CloudSync for NoCloud {
    fn state(&self, _path: &Path) -> CloudState {
        CloudState::Local
    }
}
