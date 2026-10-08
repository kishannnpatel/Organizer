//! Coquille Tauri : chaque commande est une façade fine sur `organizer-core`. L'interface
//! n'a aucun accès direct au disque : tout passe par ici, donc par les politiques.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use organizer_core::cloud::CloudSync;
use organizer_core::exec::{self, BatchReport};
use organizer_core::forbidden::{ForbiddenRules, Platform, UserDirs};
use organizer_core::journal::Journal;
use organizer_core::plan::{BlockReason, Plan, Scheme};
use organizer_core::policy::{Consent, Origin, PolicyConfig, PolicyContext, Proposal, review};
use organizer_core::scan::{Depth, SkipReason, scan};
use organizer_os::{NativeCloud, NativeTrash};
use serde::Serialize;
use tauri::Manager;

/// Identité du cœur telle que l'interface la reçoit.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct AppInfo {
    pub core_name: String,
    pub core_version: String,
}

/// Un élément affiché, chemin relatif à la racine choisie.
#[derive(Debug, Serialize)]
struct Item {
    path: String,
    detail: String,
}

/// Un déplacement proposé, tel que l'aperçu l'affiche.
#[derive(Debug, Serialize)]
struct MoveRow {
    index: usize,
    from: String,
    to: String,
    folder: String,
    why: String,
    size: u64,
}

#[derive(Debug, Serialize)]
struct PreviewDto {
    id: u64,
    root: String,
    moves: Vec<MoveRow>,
    blocked: Vec<Item>,
    skipped: Vec<Item>,
}

#[derive(Debug, Serialize)]
struct ResultDto {
    moved: Vec<Item>,
    failed: Vec<Item>,
    refused: Vec<Item>,
    kept_dirs: Vec<String>,
}

#[derive(Debug, Serialize)]
struct StartupDto {
    journal_error: Option<String>,
    recovered: Vec<Item>,
    attention: Vec<Item>,
}

/// État de l'application : journal ouvert (verrouillé), aperçus en attente de validation.
struct AppState {
    journal: Mutex<Result<Journal, String>>,
    previews: Mutex<HashMap<u64, Plan>>,
    next_preview: AtomicU64,
    home: String,
}

impl AppState {
    fn rules(&self) -> Result<ForbiddenRules, String> {
        ForbiddenRules::new(
            Platform::current(),
            &UserDirs {
                home: self.home.clone(),
                app_data: std::env::var("APPDATA").ok(),
                local_app_data: std::env::var("LOCALAPPDATA").ok(),
                system_root: std::env::var("SystemRoot").ok(),
            },
        )
        .map_err(|error| error.to_string())
    }
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

/// `~` et `~/…` désignent le dossier personnel ; tout le reste est pris tel quel.
fn expand_home(path: &str, home: &str) -> PathBuf {
    match path.strip_prefix('~') {
        Some("") => PathBuf::from(home),
        Some(rest) if rest.starts_with('/') => PathBuf::from(format!("{home}{rest}")),
        _ => PathBuf::from(path),
    }
}

fn skip_reason(reason: &SkipReason) -> String {
    match reason {
        SkipReason::Forbidden(reason) => reason.to_string(),
        SkipReason::SymbolicLink => "lien symbolique (jamais suivi)".into(),
        SkipReason::NotARegularFile => "pas un fichier ordinaire".into(),
        SkipReason::Unreadable(message) => format!("illisible : {message}"),
    }
}

fn block_reason(reason: &BlockReason) -> String {
    match reason {
        BlockReason::ForbiddenDestination(reason) => format!("destination interdite : {reason}"),
        BlockReason::CategoryFolderUnusable(reason) => {
            format!(
                "dossier de destination inutilisable : {}",
                skip_reason(reason)
            )
        }
    }
}

fn policy_context<'a>(rules: &'a ForbiddenRules, cloud: &'a dyn CloudSync) -> PolicyContext<'a> {
    PolicyContext {
        rules,
        cloud,
        config: PolicyConfig::default(),
    }
}

fn result_dto(root: &Path, report: &BatchReport, refused: Vec<Item>) -> ResultDto {
    ResultDto {
        moved: report
            .moved
            .iter()
            .map(|m| Item {
                path: relative(root, &m.from),
                detail: relative(root, &m.to),
            })
            .collect(),
        failed: report
            .failed
            .iter()
            .map(|f| Item {
                path: relative(root, &f.from),
                detail: f.error.to_string(),
            })
            .collect(),
        refused,
        kept_dirs: report.kept_dirs.iter().map(|d| relative(root, d)).collect(),
    }
}

/// Renvoie l'identité du cœur compilé dans l'application.
#[tauri::command]
fn app_info() -> AppInfo {
    let info = organizer_core::build_info();
    AppInfo {
        core_name: info.name.to_owned(),
        core_version: info.version.to_owned(),
    }
}

/// Au démarrage : termine proprement un rangement interrompu (crash, coupure).
#[tauri::command(async)]
fn startup(state: tauri::State<'_, AppState>) -> StartupDto {
    let mut guard = match state.journal.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let journal = match guard.as_mut() {
        Ok(journal) => journal,
        Err(error) => {
            return StartupDto {
                journal_error: Some(error.clone()),
                recovered: Vec::new(),
                attention: Vec::new(),
            };
        }
    };
    match exec::recover(journal, &NativeTrash) {
        Ok(report) => StartupDto {
            journal_error: None,
            recovered: report
                .completed
                .iter()
                .map(|m| Item {
                    path: m.from.to_string_lossy().into_owned(),
                    detail: m.to.to_string_lossy().into_owned(),
                })
                .collect(),
            attention: report
                .needs_attention
                .iter()
                .map(|a| Item {
                    path: a.from.to_string_lossy().into_owned(),
                    detail: a.message.clone(),
                })
                .collect(),
        },
        Err(error) => StartupDto {
            journal_error: Some(error.to_string()),
            recovered: Vec::new(),
            attention: Vec::new(),
        },
    }
}

/// Analyse un dossier et calcule l'aperçu, sans rien modifier.
#[tauri::command(async)]
fn preview(
    state: tauri::State<'_, AppState>,
    root: String,
    recursive: bool,
) -> Result<PreviewDto, String> {
    let root = root.trim();
    if root.is_empty() {
        return Err("Choisis d'abord un dossier.".into());
    }
    let root = expand_home(root, &state.home);
    if !root.is_absolute() {
        return Err("Indique un chemin complet, par exemple /Users/toi/Téléchargements.".into());
    }
    let rules = state.rules()?;
    let depth = if recursive {
        Depth::Recursive
    } else {
        Depth::TopLevel
    };
    let report = scan(&root, &rules, depth).map_err(|error| error.to_string())?;
    let plan = organizer_core::plan::propose(&report, Scheme::ByType, &rules);
    let root = plan.root.clone();

    // Revue anticipée : ce que les politiques refuseraient est montré tout de suite.
    let cloud = NativeCloud;
    let checked = review(
        &root,
        Proposal::from_plan(&plan, Origin::User),
        &policy_context(&rules, &cloud),
        Consent::Validated,
    );
    let refused_from: Vec<PathBuf> = checked
        .refused
        .iter()
        .map(|r| r.proposal.action.path().to_path_buf())
        .collect();

    let mut blocked: Vec<Item> = plan
        .blocked
        .iter()
        .map(|b| Item {
            path: relative(&root, &b.from),
            detail: block_reason(&b.reason),
        })
        .collect();
    blocked.extend(checked.refused.iter().map(|r| Item {
        path: relative(&root, r.proposal.action.path()),
        detail: r.reason.to_string(),
    }));
    let moves = plan
        .moves
        .iter()
        .enumerate()
        .filter(|(_, m)| !refused_from.contains(&m.from))
        .map(|(index, m)| MoveRow {
            index,
            from: relative(&root, &m.from),
            to: relative(&root, &m.to),
            folder: m.category.folder_name().to_owned(),
            why: m.category.reason().to_owned(),
            size: m.identity.size,
        })
        .collect();
    let skipped = plan
        .skipped
        .iter()
        .map(|s| Item {
            path: relative(&root, &s.path),
            detail: skip_reason(&s.reason),
        })
        .collect();

    let id = state.next_preview.fetch_add(1, Ordering::SeqCst);
    let mut previews = state
        .previews
        .lock()
        .map_err(|_| "état interne indisponible".to_owned())?;
    previews.clear();
    previews.insert(id, plan);
    Ok(PreviewDto {
        id,
        root: root.to_string_lossy().into_owned(),
        moves,
        blocked,
        skipped,
    })
}

/// Applique l'aperçu `id`, limité aux lignes que l'utilisateur a laissées cochées.
#[tauri::command(async)]
fn apply(
    state: tauri::State<'_, AppState>,
    id: u64,
    keep: Vec<usize>,
) -> Result<ResultDto, String> {
    if keep.is_empty() {
        return Err("Aucun fichier sélectionné.".into());
    }
    // L'aperçu ne sert qu'une fois : l'approbation porte sur la liste affichée.
    let mut plan = state
        .previews
        .lock()
        .map_err(|_| "état interne indisponible".to_owned())?
        .remove(&id)
        .ok_or("Cet aperçu n'est plus valable : relance l'analyse.")?;
    plan.moves = plan
        .moves
        .into_iter()
        .enumerate()
        .filter(|(index, _)| keep.contains(index))
        .map(|(_, m)| m)
        .collect();
    let rules = state.rules()?;
    let cloud = NativeCloud;
    let checked = review(
        &plan.root,
        Proposal::from_plan(&plan, Origin::User),
        &policy_context(&rules, &cloud),
        Consent::Validated,
    );
    let refused = checked
        .refused
        .iter()
        .map(|r| Item {
            path: relative(&plan.root, r.proposal.action.path()),
            detail: r.reason.to_string(),
        })
        .collect();
    let mut guard = state
        .journal
        .lock()
        .map_err(|_| "journal indisponible".to_owned())?;
    let journal = guard.as_mut().map_err(|error| error.clone())?;
    let report = exec::execute(journal, &rules, &NativeTrash, checked.approved)
        .map_err(|e| e.to_string())?;
    Ok(result_dto(&plan.root, &report, refused))
}

/// Annule le dernier rangement.
#[tauri::command(async)]
fn undo(state: tauri::State<'_, AppState>) -> Result<ResultDto, String> {
    let rules = state.rules()?;
    let mut guard = state
        .journal
        .lock()
        .map_err(|_| "journal indisponible".to_owned())?;
    let journal = guard.as_mut().map_err(|error| error.clone())?;
    let report = exec::undo_last(journal, &rules, &NativeTrash).map_err(|e| e.to_string())?;
    // Chemins absolus : l'annulation ne connaît pas la racine affichée.
    Ok(result_dto(Path::new(""), &report, Vec::new()))
}

/// Crée un dossier de démonstration en désordre (dossier temporaire, graine fixe).
#[tauri::command(async)]
fn create_demo() -> Result<String, String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let dir = std::env::temp_dir()
        .join(format!("organizer-demo-{stamp}"))
        .join("Bureau en désordre");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    organizer_core::demo::generate(&dir, 42).map_err(|e| e.to_string())?;
    let dir = dir.canonicalize().map_err(|e| e.to_string())?;
    Ok(dir.to_string_lossy().into_owned())
}

fn open_journal(app: &tauri::AppHandle) -> Result<Journal, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Journal::open(&dir.join("journal.jsonl")).map_err(|e| e.to_string())
}

/// Démarre l'application.
pub fn run() {
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let home = app
                .path()
                .home_dir()
                .ok()
                .and_then(|h| h.canonicalize().ok())
                .map(|h| h.to_string_lossy().into_owned())
                .unwrap_or_default();
            app.manage(AppState {
                journal: Mutex::new(open_journal(app.handle())),
                previews: Mutex::new(HashMap::new()),
                next_preview: AtomicU64::new(1),
                home,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            startup,
            preview,
            apply,
            undo,
            create_demo
        ])
        .run(tauri::generate_context!());
    if let Err(error) = result {
        eprintln!("organizer : l'application n'a pas pu démarrer : {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Contrat avec l'interface : ui/src/lib/api.ts lit exactement ces deux champs.
    #[test]
    fn app_info_serializes_the_fields_the_ui_reads() -> Result<(), serde_json::Error> {
        let json = serde_json::to_value(app_info())?;
        assert_eq!(json["core_name"], "organizer-core");
        assert!(json["core_version"].is_string());
        assert_eq!(json.as_object().map(|o| o.len()), Some(2));
        Ok(())
    }

    #[test]
    fn tilde_means_home_and_nothing_else() {
        assert_eq!(expand_home("~", "/Users/k"), PathBuf::from("/Users/k"));
        assert_eq!(
            expand_home("~/Téléchargements", "/Users/k"),
            PathBuf::from("/Users/k/Téléchargements")
        );
        assert_eq!(
            expand_home("~autre/x", "/Users/k"),
            PathBuf::from("~autre/x")
        );
        assert!(!expand_home("Documents", "/Users/k").is_absolute());
    }

    #[test]
    fn relative_paths_never_leak_the_full_root() {
        assert_eq!(
            relative(Path::new("/r"), Path::new("/r/Documents/a.pdf")),
            "Documents/a.pdf"
        );
    }
}
