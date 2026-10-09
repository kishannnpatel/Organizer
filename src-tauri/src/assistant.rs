//! Assistant et historique, côté application : « où est tel fichier ? », « quel fichier
//! contient « … » ? », « où sont passés mes fichiers ? ».
//!
//! Les outils de l'assistant sont en lecture seule (`organizer_core::assistant`). Claude
//! n'est utilisé que si l'utilisateur a enregistré **sa** clé et accepté l'envoi de la
//! question, des chemins et de courts extraits à Anthropic ; sinon, moteur local.

use std::io::Write;
use std::path::{Path, PathBuf};

use organizer_core::assistant::{
    Answer, LeftItem, Toolbox, answer_locally, answer_with_claude, describe,
};
use organizer_core::exec::{self, Place, civil_date};
use organizer_os::{ClaudeHttp, SystemSpotlight};
use serde::{Deserialize, Serialize};

use crate::{AppState, resolve_root};

/// Modèles proposés ; le premier est le défaut.
pub const MODELS: [&str; 3] = [
    "claude-sonnet-5-5",
    "claude-haiku-4-5-20251001",
    "claude-opus-5-5",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Settings {
    model: String,
    consent: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            model: MODELS[0].to_owned(),
            consent: false,
        }
    }
}

/// Réglages tels que l'interface les voit : la clé n'en sort jamais, seulement sa fin.
#[derive(Debug, Serialize)]
pub struct SettingsDto {
    model: String,
    models: Vec<String>,
    consent: bool,
    key_hint: Option<String>,
    key_from_env: bool,
}

/// Fichier privé (0600) : la clé ne doit être lisible que par l'utilisateur.
fn write_private(path: &Path, text: &str) -> Result<(), String> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        options.mode(0o600);
        let mut file = options.open(path).map_err(|e| e.to_string())?;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
        file.write_all(text.as_bytes()).map_err(|e| e.to_string())
    }
    #[cfg(not(unix))]
    {
        let mut file = options.open(path).map_err(|e| e.to_string())?;
        file.write_all(text.as_bytes()).map_err(|e| e.to_string())
    }
}

impl AppState {
    fn data_file(&self, name: &str) -> PathBuf {
        self.data_dir.join(name)
    }

    fn settings(&self) -> Settings {
        std::fs::read_to_string(self.data_file("assistant.json"))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Clé enregistrée dans l'app, sinon variable d'environnement `ANTHROPIC_API_KEY`.
    fn api_key(&self) -> (Option<String>, bool) {
        let stored = std::fs::read_to_string(self.data_file("claude-key"))
            .ok()
            .map(|k| k.trim().to_owned())
            .filter(|k| !k.is_empty());
        match stored {
            Some(key) => (Some(key), false),
            None => {
                let env = std::env::var("ANTHROPIC_API_KEY")
                    .ok()
                    .filter(|k| !k.trim().is_empty());
                let from_env = env.is_some();
                (env, from_env)
            }
        }
    }

    fn settings_dto(&self) -> SettingsDto {
        let settings = self.settings();
        let (key, key_from_env) = self.api_key();
        SettingsDto {
            model: settings.model,
            models: MODELS.iter().map(|m| (*m).to_owned()).collect(),
            consent: settings.consent,
            key_hint: key.map(|k| {
                let tail: String = k
                    .chars()
                    .rev()
                    .take(4)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect();
                format!("…{tail}")
            }),
            key_from_env,
        }
    }

    /// Éléments laissés en place lors des rangements (le plus récent par chemin).
    pub fn left_items(&self) -> Vec<LeftItem> {
        let text = std::fs::read_to_string(self.data_file("rapports.jsonl")).unwrap_or_default();
        let mut items: Vec<LeftItem> = Vec::new();
        for item in text
            .lines()
            .filter_map(|l| serde_json::from_str::<LeftItem>(l).ok())
        {
            items.retain(|i| i.path != item.path);
            items.push(item);
        }
        items.reverse();
        items
    }

    /// Note dans le rapport ce qui a été laissé en place, pour le retrouver plus tard.
    pub fn record_left(&self, items: &[LeftItem]) -> Result<(), String> {
        if items.is_empty() {
            return Ok(());
        }
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.data_file("rapports.jsonl"))
            .map_err(|e| e.to_string())?;
        let mut lines = String::new();
        for item in items {
            lines.push_str(&serde_json::to_string(item).map_err(|e| e.to_string())?);
            lines.push('\n');
        }
        file.write_all(lines.as_bytes()).map_err(|e| e.to_string())
    }
}

/// Réglages de l'assistant.
#[tauri::command]
pub fn assistant_settings(state: tauri::State<'_, AppState>) -> SettingsDto {
    state.settings_dto()
}

/// Enregistre le modèle, l'accord d'envoi et, si fournie, une nouvelle clé.
#[tauri::command]
pub fn assistant_configure(
    state: tauri::State<'_, AppState>,
    model: String,
    consent: bool,
    key: Option<String>,
) -> Result<SettingsDto, String> {
    if !MODELS.contains(&model.as_str()) {
        return Err(format!("Modèle inconnu : {model}"));
    }
    std::fs::create_dir_all(&state.data_dir).map_err(|e| e.to_string())?;
    if let Some(key) = key.map(|k| k.trim().to_owned()).filter(|k| !k.is_empty()) {
        if key.len() < 20 || key.len() > 300 || key.chars().any(char::is_whitespace) {
            return Err("Cette clé ne ressemble pas à une clé d'API Anthropic (sk-ant-…).".into());
        }
        write_private(&state.data_file("claude-key"), &key)?;
    }
    let text =
        serde_json::to_string_pretty(&Settings { model, consent }).map_err(|e| e.to_string())?;
    std::fs::write(state.data_file("assistant.json"), text).map_err(|e| e.to_string())?;
    Ok(state.settings_dto())
}

/// Oublie la clé enregistrée (le fichier est vidé, jamais supprimé).
#[tauri::command]
pub fn assistant_forget_key(state: tauri::State<'_, AppState>) -> Result<SettingsDto, String> {
    let path = state.data_file("claude-key");
    if path.exists() {
        write_private(&path, "")?;
    }
    Ok(state.settings_dto())
}

#[derive(Debug, Serialize)]
pub struct FindingDto {
    path: String,
    name: String,
    detail: String,
    source: String,
}

#[derive(Debug, Serialize)]
pub struct AnswerDto {
    text: String,
    engine: String,
    findings: Vec<FindingDto>,
    note: Option<String>,
}

fn answer_dto(answer: Answer, note: Option<String>) -> AnswerDto {
    AnswerDto {
        text: answer.text,
        engine: answer.engine,
        findings: answer
            .findings
            .into_iter()
            .map(|f| FindingDto {
                name: f
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                path: f.path.to_string_lossy().into_owned(),
                detail: f.detail,
                source: serde_json::to_value(f.source)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .unwrap_or_default(),
            })
            .collect(),
        note,
    }
}

/// Répond à une question sur l'emplacement ou le contenu des fichiers. Ne modifie rien.
#[tauri::command(async)]
pub fn ask(
    state: tauri::State<'_, AppState>,
    root: Option<String>,
    question: String,
) -> Result<AnswerDto, String> {
    let question = question.trim();
    if question.is_empty() {
        return Err("Pose ta question, par exemple : où est ma facture EDF ?".into());
    }
    if question.chars().count() > 500 {
        return Err("Question trop longue (500 caractères au plus).".into());
    }
    let root = match root.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
        Some(root) => Some(resolve_root(&state, root)?),
        None => None,
    };
    let rules = state.rules()?;
    // Le journal n'est tenu que le temps de lire l'historique, pas pendant l'appel réseau.
    let history = {
        let guard = state
            .journal
            .lock()
            .map_err(|_| "journal indisponible".to_owned())?;
        match guard.as_ref() {
            Ok(journal) => exec::whereabouts(journal).unwrap_or_default(),
            Err(_) => Vec::new(),
        }
    };
    let spotlight = SystemSpotlight;
    let tools = Toolbox {
        root,
        rules: &rules,
        history,
        left: state.left_items(),
        spotlight: &spotlight,
    };
    let settings = state.settings();
    let (key, _) = state.api_key();
    match key {
        Some(key) if settings.consent => {
            match answer_with_claude(&ClaudeHttp::new(&key), &settings.model, question, &tools) {
                Ok(answer) => Ok(answer_dto(answer, None)),
                Err(error) => Ok(answer_dto(
                    answer_locally(question, &tools),
                    Some(format!("{error} Réponse du moteur local :")),
                )),
            }
        }
        _ => Ok(answer_dto(answer_locally(question, &tools), None)),
    }
}

#[derive(Debug, Serialize)]
pub struct HistoryRow {
    name: String,
    original: String,
    now: Option<String>,
    status: String,
    detail: String,
    date: String,
    still_there: bool,
}

#[derive(Debug, Serialize)]
pub struct HistoryDto {
    moved: Vec<HistoryRow>,
    left: Vec<HistoryRow>,
}

/// Où sont passés les fichiers : tout ce que l'organisateur a touché, et ce qu'il a laissé.
#[tauri::command(async)]
pub fn history(state: tauri::State<'_, AppState>) -> Result<HistoryDto, String> {
    let whereabouts = {
        let guard = state
            .journal
            .lock()
            .map_err(|_| "journal indisponible".to_owned())?;
        let journal = guard.as_ref().map_err(|error| error.clone())?;
        exec::whereabouts(journal).map_err(|e| e.to_string())?
    };
    let name = |p: &Path| {
        p.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let moved = whereabouts
        .iter()
        .map(|w| HistoryRow {
            name: name(&w.original),
            original: w.original.to_string_lossy().into_owned(),
            now: match &w.place {
                Place::At(p) | Place::Archived(p) => Some(p.to_string_lossy().into_owned()),
                Place::BackInPlace => Some(w.original.to_string_lossy().into_owned()),
                Place::InTrash => None,
            },
            status: match &w.place {
                Place::At(_) => "rangé",
                Place::BackInPlace => "remis en place",
                Place::InTrash => "corbeille",
                Place::Archived(_) => "archivé",
            }
            .into(),
            detail: describe(w),
            date: civil_date(w.at_unix),
            still_there: w.still_there,
        })
        .collect();
    let left = state
        .left_items()
        .into_iter()
        .map(|l| HistoryRow {
            name: name(&l.path),
            original: l.path.to_string_lossy().into_owned(),
            now: Some(l.path.to_string_lossy().into_owned()),
            status: "laissé en place".into(),
            detail: l.reason.clone(),
            date: civil_date(l.at_unix),
            still_there: std::fs::symlink_metadata(&l.path).is_ok(),
        })
        .collect();
    Ok(HistoryDto { moved, left })
}

/// Montre un fichier dans le Finder (ou l'explorateur) : n'ouvre ni ne modifie le fichier.
#[tauri::command(async)]
pub fn reveal(path: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    if !path.is_absolute() || std::fs::symlink_metadata(&path).is_err() {
        return Err("Ce fichier n'existe plus à cet endroit.".into());
    }
    let mut command = if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("/usr/bin/open");
        c.arg("-R").arg(&path);
        c
    } else if cfg!(windows) {
        let mut c = std::process::Command::new("explorer");
        c.arg(format!("/select,{}", path.display()));
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(path.parent().unwrap_or(&path));
        c
    };
    // Le code de sortie d'`explorer` n'est pas fiable : seul l'échec du lancement compte.
    command
        .status()
        .map(|_| ())
        .map_err(|e| format!("Impossible d'ouvrir le gestionnaire de fichiers : {e}"))
}

/// Extensions qui lancent un programme : on les montre dans le Finder au lieu de les ouvrir,
/// pour qu'un clic sur un chemin ne puisse jamais exécuter quoi que ce soit.
const RUNNABLE: [&str; 22] = [
    "app",
    "command",
    "sh",
    "zsh",
    "bash",
    "tool",
    "pkg",
    "mpkg",
    "dmg",
    "exe",
    "msi",
    "bat",
    "cmd",
    "ps1",
    "jar",
    "scpt",
    "applescript",
    "workflow",
    "terminal",
    "py",
    "deb",
    "appimage",
];

/// Ouvre un dossier (Finder) ou un document avec son application habituelle ; un programme,
/// un installeur ou un script est seulement montré dans le Finder. Ne modifie rien.
#[tauri::command(async)]
pub fn open_path(path: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    let meta = std::fs::symlink_metadata(&path)
        .ok()
        .filter(|_| path.is_absolute())
        .ok_or("Ce fichier n'existe plus à cet endroit.")?;
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let runnable = RUNNABLE.contains(&extension.as_str());
    if meta.file_type().is_symlink() || runnable {
        return reveal(path.to_string_lossy().into_owned());
    }
    let mut command = if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("/usr/bin/open");
        c.arg(&path);
        c
    } else if cfg!(windows) {
        let mut c = std::process::Command::new("explorer");
        c.arg(&path);
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(&path);
        c
    };
    command
        .status()
        .map(|_| ())
        .map_err(|e| format!("Impossible d'ouvrir : {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_or_relative_path_is_refused_before_anything_runs() {
        assert!(open_path("/chemin/qui/n/existe/pas.pdf".into()).is_err());
        assert!(open_path("relatif.pdf".into()).is_err());
        assert!(reveal("relatif.pdf".into()).is_err());
    }
}
