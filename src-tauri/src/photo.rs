//! Espace Photographe (PLAN §10), côté application : des commandes fines qui délèguent au
//! cœur (`organizer_core::photo`). Incrément P1 : les règles d'utilisation.

use organizer_core::photo::rules::{self, Acceptance};
use serde::Serialize;

use crate::AppState;

/// Ce que l'interface doit savoir avant d'ouvrir l'espace.
#[derive(Debug, Serialize)]
pub struct RulesStatus {
    /// Version des règles en vigueur.
    version: u32,
    /// Dernière acceptation enregistrée (version et date), s'il y en a une.
    accepted: Option<Acceptance>,
    /// Vrai si les règles doivent être lues et acceptées avant le mot de passe.
    needs: bool,
}

fn rules_path(state: &AppState) -> std::path::PathBuf {
    state.data_dir.join("photo").join("regles.json")
}

fn status(state: &AppState) -> RulesStatus {
    let accepted = rules::load(&rules_path(state));
    RulesStatus {
        version: rules::CURRENT_VERSION,
        needs: rules::needs_acceptance(accepted.as_ref()),
        accepted,
    }
}

/// État des règles d'utilisation. Ne crée rien sur le disque (refuser ne laisse aucune trace).
#[tauri::command(async)]
pub fn photo_rules_status(state: tauri::State<'_, AppState>) -> RulesStatus {
    status(&state)
}

/// Enregistre l'acceptation des règles affichées : leur version et la date, rien d'autre.
#[tauri::command(async)]
pub fn photo_rules_accept(
    state: tauri::State<'_, AppState>,
    version: u32,
) -> Result<RulesStatus, String> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs();
    rules::accept(&rules_path(&state), version, now).map_err(|e| e.to_string())?;
    Ok(status(&state))
}
