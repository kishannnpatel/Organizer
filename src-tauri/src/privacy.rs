//! Confidentialité : ce que l'application garde sur cet ordinateur, et l'effacement complet
//! à la demande (« Effacer mes données »). Rien n'est jamais envoyé ailleurs (seul Claude,
//! avec la clé et l'accord de l'utilisateur, reçoit des questions).

use organizer_core::exec;
use serde::Serialize;

use crate::AppState;

/// Une donnée gardée par l'application.
#[derive(Debug, Serialize)]
pub struct StoredItem {
    name: String,
    what: String,
    bytes: u64,
    present: bool,
}

/// Ce que l'application garde, et où.
#[derive(Debug, Serialize)]
pub struct PrivacyDto {
    folder: String,
    items: Vec<StoredItem>,
}

fn file_item(state: &AppState, file: &str, what: &str) -> StoredItem {
    let bytes = std::fs::metadata(state.data_dir.join(file)).map_or(0, |m| m.len());
    StoredItem {
        name: file.into(),
        what: what.into(),
        bytes,
        present: bytes > 2,
    }
}

fn overview(state: &AppState) -> PrivacyDto {
    let mut items = vec![
        file_item(
            state,
            "journal.jsonl",
            "chemins, tailles et dates des fichiers rangés, archivés ou mis à la corbeille (pour annuler et pour « Où sont mes fichiers ») ; jamais leur contenu",
        ),
        file_item(
            state,
            "rapports.jsonl",
            "ce qui a été laissé en place lors des rangements, et pourquoi",
        ),
        file_item(
            state,
            "apprentissage.json",
            "tes règles et les corrections que tu as faites",
        ),
        file_item(
            state,
            "assistant.json",
            "le modèle Claude choisi et ton accord d'envoi",
        ),
    ];
    let store = state.key_store();
    items.push(StoredItem {
        name: format!("clé Claude ({})", store.location()),
        what: "ta clé d'API, si tu l'as enregistrée".into(),
        bytes: 0,
        present: store.load().ok().flatten().is_some(),
    });
    PrivacyDto {
        folder: state.data_dir.to_string_lossy().into_owned(),
        items,
    }
}

/// Ce que l'application garde sur cet ordinateur.
#[tauri::command(async)]
pub fn privacy_overview(state: tauri::State<'_, AppState>) -> PrivacyDto {
    overview(&state)
}

/// Efface tout ce que l'application garde : historique (l'annulation des rangements passés
/// n'est plus possible, les fichiers ne bougent pas), rapports, règles, réglages de l'IA et clé.
#[tauri::command(async)]
pub fn erase_my_data(state: tauri::State<'_, AppState>) -> Result<PrivacyDto, String> {
    // La clé et l'accord d'abord : même si le journal refuse (rangement inachevé), Claude
    // n'est plus jamais appelé.
    state.key_store().forget()?;
    let settings = state.data_dir.join("assistant.json");
    if settings.exists() {
        std::fs::write(&settings, "").map_err(|e| format!("assistant.json : {e}"))?;
    }
    {
        let mut guard = state
            .journal
            .lock()
            .map_err(|_| "journal indisponible".to_owned())?;
        let journal = guard.as_mut().map_err(|error| error.clone())?;
        exec::forget_history(journal).map_err(|e| e.to_string())?;
    }
    // Fichiers vidés, jamais supprimés (THREATS F7) ; un fichier absent reste absent.
    for file in ["rapports.jsonl", "apprentissage.json"] {
        let path = state.data_dir.join(file);
        if path.exists() {
            std::fs::write(&path, "").map_err(|e| format!("{file} : {e}"))?;
        }
    }
    Ok(overview(&state))
}
