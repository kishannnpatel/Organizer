//! Confidentialité (RGPD) : ce que l'application garde sur cet ordinateur (droit d'accès),
//! l'export lisible de tout cela (portabilité, art. 20) et l'effacement complet à la demande
//! (« Effacer mes données », art. 17). Rien n'est jamais envoyé ailleurs (seul Claude,
//! avec la clé et l'accord de l'utilisateur, reçoit des questions).

use organizer_core::exec;
use organizer_os::secret::KeyStore;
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
    /// Ce qui n'a pas pu être effacé, et pourquoi (le reste l'a été).
    warning: Option<String>,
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

fn overview(state: &AppState, store: &KeyStore) -> PrivacyDto {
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
        file_item(
            state,
            "papiers.json",
            "chemins de tes pièces d'identité, leur type et leur date d'expiration ; jamais leur contenu",
        ),
        file_item(
            state,
            crate::papers::REMINDER_FILE,
            "le dernier rappel de renouvellement préparé pour Calendrier",
        ),
        file_item(
            state,
            "disques.json",
            "noms, tailles et dates des fichiers des disques externes que tu as catalogués ; jamais leur contenu",
        ),
    ];
    items.push(StoredItem {
        name: format!("clé Claude ({})", store.location()),
        what: "ta clé d'API, si tu l'as enregistrée".into(),
        bytes: 0,
        present: store.load().ok().flatten().is_some(),
    });
    PrivacyDto {
        folder: state.data_dir.to_string_lossy().into_owned(),
        items,
        warning: None,
    }
}

/// Lignes JSON d'un fichier `.jsonl` (une ligne abîmée est gardée telle quelle, en texte).
fn json_lines(text: &str) -> Vec<serde_json::Value> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap_or_else(|_| serde_json::Value::String(l.into())))
        .collect()
}

/// Exporte tout ce que l'application garde dans un fichier JSON lisible, créé dans le dossier
/// choisi (jamais par-dessus un fichier existant). La clé d'API n'est jamais exportée.
#[tauri::command(async)]
pub fn export_my_data(state: tauri::State<'_, AppState>, folder: String) -> Result<String, String> {
    let folder = std::path::PathBuf::from(folder);
    if !folder.is_absolute() || !folder.is_dir() {
        return Err("Dossier introuvable.".into());
    }
    let read = |file: &str| std::fs::read_to_string(state.data_dir.join(file)).unwrap_or_default();
    let object = |file: &str| {
        serde_json::from_str::<serde_json::Value>(&read(file)).unwrap_or(serde_json::Value::Null)
    };
    let export = serde_json::json!({
        "application": "Organizer",
        "contenu": "tout ce que l'application garde sur cet ordinateur (RGPD, art. 15 et 20)",
        "journal": json_lines(&read("journal.jsonl")),
        "rapports": json_lines(&read("rapports.jsonl")),
        "apprentissage": object("apprentissage.json"),
        "assistant": object("assistant.json"),
        "disques": object("disques.json"),
        "papiers": object("papiers.json"),
        "cle_claude": if state.key_store().load().ok().flatten().is_some() {
            "enregistrée sur cet ordinateur, volontairement non exportée"
        } else {
            "aucune"
        },
    });
    let text = serde_json::to_string_pretty(&export).map_err(|e| e.to_string())?;
    for n in 1..100 {
        let name = if n == 1 {
            "Organizer - mes données.json".to_owned()
        } else {
            format!("Organizer - mes données ({n}).json")
        };
        let path = folder.join(name);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                use std::io::Write;
                file.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
                return Ok(path.to_string_lossy().into_owned());
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Export impossible : {e}")),
        }
    }
    Err("Export impossible : trop de fichiers du même nom.".into())
}

/// Ce que l'application garde sur cet ordinateur.
#[tauri::command(async)]
pub fn privacy_overview(state: tauri::State<'_, AppState>) -> PrivacyDto {
    overview(&state, &state.key_store())
}

/// Efface tout ce que l'application garde : historique (l'annulation des rangements passés
/// n'est plus possible, les fichiers ne bougent pas), rapports, règles, catalogue des disques, papiers,
/// réglages de l'IA et clé.
#[tauri::command(async)]
pub fn erase_my_data(state: tauri::State<'_, AppState>) -> Result<PrivacyDto, String> {
    erase(&state, &state.key_store())
}

fn erase(state: &AppState, store: &KeyStore) -> Result<PrivacyDto, String> {
    // La clé et l'accord d'abord : même si le journal refuse (rangement inachevé), Claude
    // n'est plus jamais appelé. Un trousseau qui refuse (accès refusé, verrouillé) n'empêche
    // pas d'effacer le reste : l'accord retiré suffit pour que rien ne parte, et on le dit.
    let key_error = store.forget().err();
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
    for file in [
        "rapports.jsonl",
        "apprentissage.json",
        "disques.json",
        "papiers.json",
        crate::papers::REMINDER_FILE,
    ] {
        let path = state.data_dir.join(file);
        if path.exists() {
            std::fs::write(&path, "").map_err(|e| format!("{file} : {e}"))?;
        }
    }
    let mut dto = overview(state, store);
    dto.warning = key_error.map(|error| {
        format!(
            "Tout est effacé sauf la clé Claude, que le trousseau n'a pas laissé retirer ({error}). \
             Plus rien ne part chez Claude (accord retiré). Pour retirer la clé : Trousseaux \
             d'accès, élément « fr.kishanpatel.organizer »."
        )
    });
    Ok(dto)
}

#[cfg(test)]
mod tests {
    use super::*;
    use organizer_os::secret::SecretBackend;

    /// Trousseau qui refuse tout (accès refusé par l'utilisateur, trousseau verrouillé…).
    struct Refusing;

    impl SecretBackend for Refusing {
        fn get(&self) -> Result<Option<String>, String> {
            Ok(None)
        }
        fn set(&self, _secret: &str) -> Result<(), String> {
            Err("trousseau : accès refusé".into())
        }
        fn delete(&self) -> Result<(), String> {
            Err("trousseau : accès refusé".into())
        }
        fn label(&self) -> &'static str {
            "trousseau de test"
        }
    }

    // Bug : si le trousseau refusait l'accès, « Effacer mes données » n'effaçait rien du
    // tout (l'erreur du trousseau arrêtait l'effacement avant le reste).
    #[test]
    fn a_refusing_keychain_does_not_block_the_erasure() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let home = dir.path().canonicalize()?;
        let state = crate::tests::test_state(&home)?;
        for file in [
            "apprentissage.json",
            "rapports.jsonl",
            "assistant.json",
            "disques.json",
            "papiers.json",
        ] {
            std::fs::write(state.data_dir.join(file), "{\"des\": \"données\"}")?;
        }
        let store = KeyStore::with_backend(Box::new(Refusing), state.data_dir.join("claude-key"));

        let dto = erase(&state, &store)?;

        for file in [
            "apprentissage.json",
            "rapports.jsonl",
            "assistant.json",
            "disques.json",
            "papiers.json",
        ] {
            assert_eq!(
                std::fs::read_to_string(state.data_dir.join(file))?,
                "",
                "{file}"
            );
        }
        assert!(dto.warning.is_some_and(|w| w.contains("accès refusé")));
        Ok(())
    }
}
