//! Confidentialité (RGPD) : ce que l'application garde sur cet ordinateur (droit d'accès),
//! l'export lisible de tout cela (portabilité, art. 20) et l'effacement complet à la demande
//! (« Effacer mes données », art. 17). Rien n'est jamais envoyé ailleurs (seul Claude,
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

/// Taille totale des fichiers d'un dossier des données de l'app (le coffre photo).
fn folder_item(state: &AppState, folder: &str, what: &str) -> StoredItem {
    let bytes = walkdir_size(&state.data_dir.join(folder));
    StoredItem {
        name: format!("{folder}/"),
        what: what.into(),
        bytes,
        present: bytes > 0,
    }
}

fn walkdir_size(dir: &std::path::Path) -> u64 {
    std::fs::read_dir(dir).map_or(0, |entries| {
        entries
            .filter_map(Result::ok)
            .filter_map(|e| e.metadata().ok())
            .filter(std::fs::Metadata::is_file)
            .map(|m| m.len())
            .sum()
    })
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
        file_item(
            state,
            "photo/regles.json",
            "Espace Photographe : version et date d'acceptation des règles d'utilisation",
        ),
        file_item(
            state,
            "photo/verrou.json",
            "Espace Photographe : ta clé, chiffrée par ton mot de passe (jamais le mot de passe lui-même)",
        ),
        file_item(
            state,
            "photo/essais.json",
            "Espace Photographe : nombre d'essais de mot de passe ratés",
        ),
        file_item(
            state,
            "photo/imports.jsonl",
            "Espace Photographe : journal des imports (date, carte, dossiers créés, nombres)",
        ),
        file_item(
            state,
            "photo/xmp-journal.jsonl",
            "Espace Photographe : contenu des XMP avant chaque écriture, pour annuler",
        ),
        folder_item(
            state,
            "photo/coffre",
            "Espace Photographe : coffre chiffré (réglages, et plus tard miniatures et analyses)",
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
        "espace_photographe": {
            "regles_acceptees": object("photo/regles.json"),
            "mot_de_passe_cree": state.data_dir.join("photo/verrou.json").metadata().is_ok_and(|m| m.len() > 2),
            "coffre": "chiffré par ton mot de passe : volontairement non exporté",
        },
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
    overview(&state)
}

/// Efface tout ce que l'application garde : historique (l'annulation des rangements passés
/// n'est plus possible, les fichiers ne bougent pas), rapports, règles, réglages de l'IA et clé.
#[tauri::command(async)]
pub fn erase_my_data(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<PrivacyDto, String> {
    // L'Espace Photographe est verrouillé et son coffre détruit (aucune photo n'est touchée).
    crate::photo::lock_now(&app);
    crate::photo::reset_space(&state)?;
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
    for file in [
        "rapports.jsonl",
        "apprentissage.json",
        "photo/regles.json",
        "photo/imports.jsonl",
        "photo/xmp-journal.jsonl",
    ] {
        let path = state.data_dir.join(file);
        if path.exists() {
            std::fs::write(&path, "").map_err(|e| format!("{file} : {e}"))?;
        }
    }
    Ok(overview(&state))
}
