//! Règles d'utilisation de l'Espace Photographe (SPEC-photo §2.0) : leur numéro de version
//! et l'acceptation enregistrée localement, **version et date, rien d'autre**.
//!
//! Le texte des règles vit dans l'interface (`ui/src/lib/photoRules.ts`), repris mot pour mot
//! de la spécification, avec le même numéro de version (un test de l'interface le vérifie).
//! Toute modification du texte augmente [`CURRENT_VERSION`] : les règles sont alors
//! redemandées avant le déverrouillage.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::exec::civil_date;

/// Version actuelle des règles.
pub const CURRENT_VERSION: u32 = 1;

/// Une acceptation : quelle version, et quand (ISO 8601, UTC).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Acceptance {
    pub version: u32,
    pub date: String,
}

/// Erreur d'enregistrement de l'acceptation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AcceptError {
    /// L'interface a montré une autre version que celle en vigueur.
    WrongVersion { shown: u32, current: u32 },
    /// Écriture impossible.
    Io(String),
}

impl std::fmt::Display for AcceptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::WrongVersion { shown, current } => write!(
                f,
                "les règles affichées (version {shown}) ne sont pas celles en vigueur (version {current})"
            ),
            Self::Io(why) => write!(f, "acceptation non enregistrée : {why}"),
        }
    }
}

impl std::error::Error for AcceptError {}

/// Vrai si les règles doivent être (re)montrées et acceptées avant le mot de passe : jamais
/// acceptées, ou acceptées dans une version plus ancienne.
pub fn needs_acceptance(accepted: Option<&Acceptance>) -> bool {
    accepted.is_none_or(|a| a.version < CURRENT_VERSION)
}

/// L'acceptation enregistrée. Un fichier absent, vidé (« Effacer mes données ») ou illisible
/// vaut « jamais acceptées » : les règles sont simplement redemandées. Ne crée rien.
pub fn load(path: &Path) -> Option<Acceptance> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

/// Date ISO 8601 en UTC (`AAAA-MM-JJTHH:MM:SSZ`) d'un instant Unix.
pub fn iso_utc(at_unix: u64) -> String {
    let seconds = at_unix % 86_400;
    format!(
        "{}T{:02}:{:02}:{:02}Z",
        civil_date(at_unix),
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

/// Enregistre l'acceptation des règles affichées (`shown`) à l'instant `at_unix`. Refusé si
/// ce n'est pas la version en vigueur. Seuls la version et la date sont écrites.
pub fn accept(path: &Path, shown: u32, at_unix: u64) -> Result<Acceptance, AcceptError> {
    if shown != CURRENT_VERSION {
        return Err(AcceptError::WrongVersion {
            shown,
            current: CURRENT_VERSION,
        });
    }
    let acceptance = Acceptance {
        version: shown,
        date: iso_utc(at_unix),
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| AcceptError::Io(e.to_string()))?;
    }
    let text = serde_json::to_string(&acceptance).map_err(|e| AcceptError::Io(e.to_string()))?;
    std::fs::write(path, text).map_err(|e| AcceptError::Io(e.to_string()))?;
    Ok(acceptance)
}
