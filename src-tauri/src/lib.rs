//! Coquille Tauri : chaque commande est une façade fine sur `organizer-core`. L'interface
//! n'a aucun accès direct au disque : tout passe par ici, donc par les politiques.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use organizer_core::analysis;
use organizer_core::cloud::CloudSync;
use organizer_core::exec::{self, BatchReport};
use organizer_core::forbidden::{ForbiddenRules, Platform, UserDirs};
use organizer_core::identity::FileIdentity;
use organizer_core::journal::Journal;
use organizer_core::learn::{Learning, UserRule};
use organizer_core::plan::{BlockReason, Plan, Scheme};
use organizer_core::policy::Action;
use organizer_core::policy::{Consent, Origin, PolicyConfig, PolicyContext, Proposal, review};
use organizer_core::scan::{Depth, SkipReason, scan};
use organizer_os::{NativeCloud, NativeTrash};
use serde::{Deserialize, Serialize};
use tauri::Manager;

mod assistant;
mod backup;
mod disks;
mod fans;
mod icloud;
mod kits;
mod papers;
mod privacy;
mod sha256;
mod storage;
mod traces;
mod watch;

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
    stage: String,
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
    /// Racine du rangement (chemin complet) ; vide pour une annulation.
    root: String,
    moved: Vec<Item>,
    failed: Vec<Item>,
    refused: Vec<Item>,
    /// Laissés à leur place, avec la raison (applications, dépôts git, décochés…).
    left: Vec<Item>,
    kept_dirs: Vec<String>,
    /// Mis à la corbeille par une annulation : copies et archives que le lot avait créées.
    removed: Vec<String>,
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
    /// Dossier des données de l'app (journal, apprentissage, rapports, réglages).
    data_dir: PathBuf,
    learning_path: PathBuf,
    watcher: Mutex<Option<notify::RecommendedWatcher>>,
    previews: Mutex<HashMap<u64, Plan>>,
    next_preview: AtomicU64,
    home: String,
}

/// Règles et exemples appris, lus dans `path` (fichier absent ou vidé = rien d'appris).
pub(crate) fn read_learning(path: &Path) -> Result<Learning, String> {
    match std::fs::read_to_string(path) {
        // Vidé par « Effacer mes données » : rien d'appris.
        Ok(text) if text.trim().is_empty() => Ok(Learning::default()),
        Ok(text) => {
            serde_json::from_str(&text).map_err(|e| format!("apprentissage illisible : {e}"))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Learning::default()),
        Err(error) => Err(error.to_string()),
    }
}

impl AppState {
    /// Règles et exemples appris (fichier absent = rien d'appris).
    fn learning(&self) -> Result<Learning, String> {
        read_learning(&self.learning_path)
    }

    fn save_learning(&self, learning: &Learning) -> Result<(), String> {
        let text = serde_json::to_string_pretty(learning).map_err(|e| e.to_string())?;
        std::fs::write(&self.learning_path, text).map_err(|e| e.to_string())
    }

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

/// Pourquoi un élément reste à sa place ; une application le dit clairement.
fn left_reason(path: &Path, reason: &SkipReason) -> String {
    let is_app = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("app"));
    if is_app {
        "application : Organizer ne déplace jamais une application, elle reste ici".into()
    } else {
        skip_reason(reason)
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

fn result_dto(root: &Path, report: &BatchReport, refused: Vec<Item>, left: Vec<Item>) -> ResultDto {
    ResultDto {
        root: root.to_string_lossy().into_owned(),
        left,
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
        removed: report
            .trashed
            .iter()
            .map(|t| relative(root, &t.original))
            .collect(),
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
    preview_folder(&state, root, recursive)
}

fn preview_folder(state: &AppState, root: String, recursive: bool) -> Result<PreviewDto, String> {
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
    let learning = state.learning()?;
    let plan = organizer_core::plan::propose_learned(&report, Scheme::ByType, &rules, &learning);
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
            folder: m
                .to
                .parent()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            why: m.why.clone(),
            stage: match m.stage {
                organizer_core::plan::Stage::Rule => "règle".into(),
                organizer_core::plan::Stage::UserRule => "ta règle".into(),
                organizer_core::plan::Stage::Similarity => "ressemblance".into(),
            },
            size: m.identity.size,
        })
        .collect();
    let skipped = plan
        .skipped
        .iter()
        .map(|s| Item {
            path: relative(&root, &s.path),
            detail: left_reason(&s.path, &s.reason),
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
    overrides: Option<Vec<(usize, String)>>,
) -> Result<ResultDto, String> {
    apply_preview(&state, id, keep, overrides.unwrap_or_default())
}

fn apply_preview(
    state: &AppState,
    id: u64,
    keep: Vec<usize>,
    overrides: Vec<(usize, String)>,
) -> Result<ResultDto, String> {
    if keep.is_empty() {
        return Err("Aucun fichier sélectionné.".into());
    }
    // Destinations corrigées vérifiées avant de consommer l'aperçu : une faute de frappe
    // ne doit pas obliger à tout recommencer (décochages et corrections compris).
    let overrides = overrides
        .into_iter()
        .map(|(index, folder)| {
            organizer_core::learn::valid_folder(&folder)
                .map(|folder| (index, folder))
                .map_err(|error| format!("« {} » : {error}", folder.trim()))
        })
        .collect::<Result<Vec<_>, String>>()?;
    // L'aperçu ne sert qu'une fois : l'approbation porte sur la liste affichée.
    let mut plan = state
        .previews
        .lock()
        .map_err(|_| "état interne indisponible".to_owned())?
        .remove(&id)
        .ok_or("Cet aperçu n'est plus valable : relance l'analyse.")?;
    // Destinations corrigées par l'utilisateur : appliquées et retenues comme exemples.
    let mut learning = state.learning()?;
    for (index, folder) in overrides {
        if let Some(m) = plan.moves.get_mut(index)
            && let Some(name) = m.from.file_name().map(|n| n.to_os_string())
        {
            m.to = plan.root.join(&folder).join(&name);
            learning.remember(&name.to_string_lossy(), &folder)?;
        }
    }
    state.save_learning(&learning)?;
    // Ce qui reste à sa place, noté pour le rapport et pour « où est… ? » plus tard.
    let mut left: Vec<(PathBuf, String)> = plan
        .skipped
        .iter()
        .map(|s| (s.path.clone(), left_reason(&s.path, &s.reason)))
        .collect();
    left.extend(
        plan.blocked
            .iter()
            .map(|b| (b.from.clone(), block_reason(&b.reason))),
    );
    left.extend(
        plan.moves
            .iter()
            .enumerate()
            .filter(|(index, _)| !keep.contains(index))
            .map(|(_, m)| {
                (
                    m.from.clone(),
                    "décoché par toi : reste à sa place".to_owned(),
                )
            }),
    );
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
    let checked_refusals: Vec<(PathBuf, String)> = checked
        .refused
        .iter()
        .map(|r| (r.proposal.action.path().to_path_buf(), r.reason.to_string()))
        .collect();
    let refused = checked_refusals
        .iter()
        .map(|(path, why)| Item {
            path: relative(&plan.root, path),
            detail: why.clone(),
        })
        .collect();
    let mut guard = state
        .journal
        .lock()
        .map_err(|_| "journal indisponible".to_owned())?;
    let journal = guard.as_mut().map_err(|error| error.clone())?;
    let report = exec::execute(journal, &rules, &NativeTrash, checked.approved)
        .map_err(|e| e.to_string())?;
    drop(guard);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let failed_or_refused: Vec<(PathBuf, String)> = report
        .failed
        .iter()
        .map(|f| (f.from.clone(), f.error.to_string()))
        .chain(
            checked_refusals
                .iter()
                .map(|(p, why)| (p.clone(), why.clone())),
        )
        .collect();
    let records: Vec<organizer_core::assistant::LeftItem> = left
        .iter()
        .chain(failed_or_refused.iter())
        .map(|(path, reason)| organizer_core::assistant::LeftItem {
            path: path.clone(),
            reason: reason.clone(),
            at_unix: now,
        })
        .collect();
    // Le rangement est fait : un rapport non écrit ne doit pas le faire passer pour un échec.
    if let Err(error) = state.record_left(&records) {
        eprintln!("organizer : rapport non enregistré : {error}");
    }
    let left = left
        .iter()
        .map(|(path, reason)| Item {
            path: relative(&plan.root, path),
            detail: reason.clone(),
        })
        .collect();
    Ok(result_dto(&plan.root, &report, refused, left))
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
    Ok(result_dto(Path::new(""), &report, Vec::new(), Vec::new()))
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

/// Racine choisie par l'utilisateur, développée et résolue.
pub(crate) fn resolve_root(state: &AppState, root: &str) -> Result<PathBuf, String> {
    let root = root.trim();
    if root.is_empty() {
        return Err("Choisis d'abord un dossier.".into());
    }
    let root = expand_home(root, &state.home);
    if !root.is_absolute() {
        return Err("Indique un chemin complet, par exemple /Users/toi/Téléchargements.".into());
    }
    root.canonicalize()
        .map_err(|e| format!("Dossier introuvable : {e}"))
}

/// Date lisible (AAAA-MM-JJ, UTC).
fn day(time: std::time::SystemTime) -> String {
    let secs = time
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Résultat d'une analyse de ménage : où elle a cherché, et ce qu'elle suggère.
#[derive(Debug, Serialize)]
struct Found<T> {
    /// Dossier de référence : les chemins des suggestions sont relatifs à lui.
    root: String,
    /// Dossiers parcourus (noms), pour le dire à l'utilisateur.
    scope: Vec<String>,
    /// Faux si la recherche a été arrêtée au bout du temps imparti.
    complete: bool,
    rows: Vec<T>,
}

/// Sans dossier choisi : les dossiers habituels (Bureau, Documents, Téléchargements…),
/// chemins relatifs au dossier personnel. Avec un dossier : lui seul.
fn scope(state: &AppState, root: Option<&str>) -> Result<(PathBuf, Vec<PathBuf>), String> {
    match root.map(str::trim).filter(|r| !r.is_empty()) {
        Some(root) => {
            let root = resolve_root(state, root)?;
            Ok((root.clone(), vec![root]))
        }
        None => {
            let home = resolve_root(state, "~")?;
            let folders = analysis::usual_folders(&home);
            if folders.is_empty() {
                return Err(
                    "Aucun dossier habituel (Bureau, Documents, Téléchargements…) trouvé.".into(),
                );
            }
            Ok((home, folders))
        }
    }
}

fn scope_names(root: &Path, roots: &[PathBuf]) -> Vec<String> {
    roots
        .iter()
        .map(|r| {
            let rel = relative(root, r);
            if rel.is_empty() {
                r.to_string_lossy().into_owned()
            } else {
                rel
            }
        })
        .collect()
}

/// Limite de temps d'une recherche de suggestions dans tous les dossiers habituels.
const SUGGESTION_BUDGET: std::time::Duration = std::time::Duration::from_secs(60);

#[derive(Debug, Serialize)]
struct ForgottenRow {
    path: String,
    last_used: String,
    source: String,
    files: usize,
    bytes: u64,
    protected: bool,
}

/// Sous-dossiers dont rien n'a servi depuis `months` mois : dans le dossier choisi, ou
/// sinon dans chacun des dossiers habituels.
#[tauri::command(async)]
fn forgotten(
    state: tauri::State<'_, AppState>,
    root: Option<String>,
    months: u32,
) -> Result<Found<ForgottenRow>, String> {
    if !(1..=240).contains(&months) {
        return Err("Le seuil doit être compris entre 1 mois et 20 ans.".into());
    }
    let chosen = root.as_deref().is_some_and(|r| !r.trim().is_empty());
    let (root, roots) = scope(&state, root.as_deref())?;
    let rules = state.rules()?;
    // Un mois = 30,44 jours (année de 365,25 jours / 12).
    let threshold = std::time::Duration::from_secs(u64::from(months) * 2_629_800);
    let mut found = Vec::new();
    for dir in &roots {
        match analysis::forgotten_folders(dir, &rules, threshold, std::time::SystemTime::now()) {
            Ok(list) => found.extend(list),
            Err(error) if chosen => return Err(error.to_string()),
            Err(_) => {}
        }
    }
    found.sort_by_key(|f| f.last_used);
    let rows = found
        .into_iter()
        .map(|f| ForgottenRow {
            path: relative(&root, &f.path),
            last_used: day(f.last_used),
            source: match f.source {
                analysis::DateSource::LastAccess => "dernière ouverture".into(),
                analysis::DateSource::Modification => {
                    "date de modification (dernière ouverture indisponible)".into()
                }
            },
            files: f.files,
            bytes: f.bytes,
            protected: f.protected,
        })
        .collect();
    Ok(Found {
        root: root.to_string_lossy().into_owned(),
        scope: scope_names(&root, &roots),
        complete: true,
        rows,
    })
}

#[derive(Debug, Serialize)]
struct OldDownloadRow {
    path: String,
    /// « installer », « archive », « unfinished », « folder » ou « other ».
    kind: &'static str,
    bytes: u64,
    last_used: String,
    source: String,
    /// Raison pour laquelle les politiques le garderaient (photo, papier, code…), s'il y en a.
    refused: Option<String>,
}

/// Le dossier des téléchargements du compte (« Downloads », ou « Téléchargements »).
fn downloads_dir(home: &Path) -> Option<PathBuf> {
    ["Downloads", "Téléchargements"]
        .iter()
        .map(|n| home.join(n))
        .find(|p| p.is_dir())
}

/// Vieux téléchargements (à la CleanMyMac) : ce qui traîne dans les téléchargements sans
/// avoir servi depuis `months` mois. Lecture seule ; la corbeille passe ensuite par `act`.
#[tauri::command(async)]
fn old_downloads(
    state: tauri::State<'_, AppState>,
    months: u32,
) -> Result<Found<OldDownloadRow>, String> {
    find_old_downloads(&state, months, std::time::SystemTime::now())
}

fn find_old_downloads(
    state: &AppState,
    months: u32,
    now: std::time::SystemTime,
) -> Result<Found<OldDownloadRow>, String> {
    if !(1..=120).contains(&months) {
        return Err("Le seuil doit être compris entre 1 mois et 10 ans.".into());
    }
    let home = resolve_root(state, "~")?;
    let root = downloads_dir(&home).ok_or("Aucun dossier Téléchargements trouvé.")?;
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let rules = state.rules()?;
    let threshold = std::time::Duration::from_secs(u64::from(months) * 2_629_800);
    let found =
        analysis::old_downloads(&root, &rules, threshold, now).map_err(|e| e.to_string())?;
    // Revue anticipée : ce que les politiques refuseraient de jeter est dit tout de suite.
    let cloud = NativeCloud;
    let proposals = found
        .iter()
        .map(|f| Proposal {
            action: Action::Trash {
                path: f.path.clone(),
                identity: None,
            },
            origin: Origin::User,
        })
        .collect();
    let checked = review(
        &root,
        proposals,
        &policy_context(&rules, &cloud),
        Consent::ValidatedTwice,
    );
    let refusals: HashMap<PathBuf, String> = checked
        .refused
        .iter()
        .map(|r| (r.proposal.action.path().to_path_buf(), r.reason.short()))
        .collect();
    Ok(Found {
        root: root.to_string_lossy().into_owned(),
        scope: vec![relative(&home, &root)],
        complete: true,
        rows: found
            .into_iter()
            .map(|f| OldDownloadRow {
                refused: refusals.get(&f.path).cloned(),
                path: relative(&root, &f.path),
                kind: match f.kind {
                    analysis::DownloadKind::Installer => "installer",
                    analysis::DownloadKind::Archive => "archive",
                    analysis::DownloadKind::Unfinished => "unfinished",
                    analysis::DownloadKind::Folder => "folder",
                    analysis::DownloadKind::Other => "other",
                },
                bytes: f.bytes,
                last_used: day(f.last_used),
                source: match f.source {
                    analysis::DateSource::LastAccess => "dernière ouverture".into(),
                    analysis::DateSource::Modification => {
                        "date de modification (dernière ouverture indisponible)".into()
                    }
                },
            })
            .collect(),
    })
}

/// Un fichier d'une séance de travail.
#[derive(Debug, Serialize)]
struct SessionFile {
    /// Chemin complet (pour l'ouvrir).
    path: String,
    /// Chemin depuis le dossier personnel (pour l'afficher).
    shown: String,
    /// Date de modification (secondes depuis 1970) : l'interface l'affiche à l'heure locale.
    modified: u64,
}

#[derive(Debug, Serialize)]
struct SessionDto {
    start: u64,
    end: u64,
    files: Vec<SessionFile>,
}

fn unix(time: std::time::SystemTime) -> u64 {
    time.duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Reprendre mon travail : les séances de travail des `days` derniers jours, d'après les
/// dates de modification des fichiers des dossiers habituels. Lecture seule.
#[tauri::command(async)]
fn work_sessions(
    state: tauri::State<'_, AppState>,
    days: u32,
) -> Result<Found<SessionDto>, String> {
    find_work_sessions(&state, days, std::time::SystemTime::now())
}

fn find_work_sessions(
    state: &AppState,
    days: u32,
    now: std::time::SystemTime,
) -> Result<Found<SessionDto>, String> {
    if !(1..=90).contains(&days) {
        return Err("La période doit être comprise entre 1 et 90 jours.".into());
    }
    let (home, roots) = scope(state, None)?;
    let rules = state.rules()?;
    let since = now - std::time::Duration::from_secs(u64::from(days) * 86_400);
    let (sessions, complete) = analysis::work_sessions(
        &roots,
        &rules,
        since,
        now,
        // Une pause de plus de 45 minutes ouvre une nouvelle séance.
        std::time::Duration::from_secs(45 * 60),
        Some(std::time::Instant::now() + SUGGESTION_BUDGET),
    );
    Ok(Found {
        root: home.to_string_lossy().into_owned(),
        scope: scope_names(&home, &roots),
        complete,
        rows: sessions
            .into_iter()
            .map(|s| SessionDto {
                start: unix(s.start),
                end: unix(s.end),
                files: s
                    .files
                    .into_iter()
                    .map(|(path, modified)| SessionFile {
                        shown: relative(&home, &path),
                        path: path.to_string_lossy().into_owned(),
                        modified: unix(modified),
                    })
                    .collect(),
            })
            .collect(),
    })
}

#[derive(Debug, Serialize)]
struct EmptyRow {
    path: String,
    modified: String,
}

#[derive(Debug, Serialize)]
struct EmptyDto {
    /// Dossier parcouru (le dossier personnel) : les chemins sont relatifs à lui.
    root: String,
    folders: Vec<EmptyRow>,
    /// Faux si le parcours a été arrêté au bout d'une minute.
    complete: bool,
}

/// Tous les dossiers vides du dossier personnel (les plus hauts seulement), trouvés par
/// l'application elle-même : hors `~/Library`, dossiers cachés, dépôts git, dépendances.
#[tauri::command(async)]
fn empty_folders(state: tauri::State<'_, AppState>) -> Result<EmptyDto, String> {
    let root = resolve_root(&state, "~")?;
    let rules = state.rules()?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let (found, complete) =
        analysis::empty_folders_until(&root, &rules, Some(deadline)).map_err(|e| e.to_string())?;
    Ok(EmptyDto {
        root: root.to_string_lossy().into_owned(),
        folders: found
            .into_iter()
            .map(|f| EmptyRow {
                path: relative(&root, &f.path),
                modified: f.modified.map(day).unwrap_or_else(|| "-".into()),
            })
            .collect(),
        complete,
    })
}

#[derive(Debug, Serialize)]
struct DuplicateRow {
    keep: String,
    copies: Vec<String>,
    size: u64,
    /// Copies que les politiques refuseraient de mettre à la corbeille (photo, papier
    /// administratif, code, fichier récent…), avec la raison : montrées, jamais cochées.
    refused: Vec<Item>,
}

/// Doublons exacts : dans le dossier choisi, ou sinon dans tous les dossiers habituels à
/// la fois (une copie du Bureau et l'original des Téléchargements sont trouvés ensemble).
#[tauri::command(async)]
fn duplicates(
    state: tauri::State<'_, AppState>,
    root: Option<String>,
) -> Result<Found<DuplicateRow>, String> {
    find_duplicates(&state, root.as_deref())
}

fn find_duplicates(state: &AppState, root: Option<&str>) -> Result<Found<DuplicateRow>, String> {
    let (root, roots) = scope(state, root)?;
    let rules = state.rules()?;
    let cloud = NativeCloud;
    let (groups, complete) = analysis::duplicates_in(
        &roots,
        &rules,
        &cloud,
        Some(std::time::Instant::now() + SUGGESTION_BUDGET),
    );
    // Revue anticipée, comme pour l'aperçu du rangement : ce que les politiques refuseraient
    // est dit tout de suite, au lieu d'un « 0 action effectuée » après coup.
    let proposals = groups
        .iter()
        .flat_map(|g| &g.copies)
        .map(|(path, _)| Proposal {
            action: Action::Trash {
                path: path.clone(),
                identity: None,
            },
            origin: Origin::User,
        })
        .collect();
    let checked = review(
        &root,
        proposals,
        &policy_context(&rules, &cloud),
        Consent::ValidatedTwice,
    );
    let refusals: HashMap<PathBuf, String> = checked
        .refused
        .iter()
        .map(|r| (r.proposal.action.path().to_path_buf(), r.reason.short()))
        .collect();
    Ok(Found {
        root: root.to_string_lossy().into_owned(),
        scope: scope_names(&root, &roots),
        complete,
        rows: groups
            .into_iter()
            .map(|g| DuplicateRow {
                keep: relative(&root, &g.keep),
                copies: g.copies.iter().map(|(p, _)| relative(&root, p)).collect(),
                size: g.size,
                refused: g
                    .copies
                    .iter()
                    .filter_map(|(p, _)| {
                        refusals.get(p).map(|why| Item {
                            path: relative(&root, p),
                            detail: why.clone(),
                        })
                    })
                    .collect(),
            })
            .collect(),
    })
}

/// Une version d'un fichier, datée et mesurée.
#[derive(Debug, Serialize)]
struct VersionItem {
    path: String,
    modified: String,
    size: u64,
    /// Raison pour laquelle les politiques la garderaient, s'il y en a une.
    refused: Option<String>,
}

#[derive(Debug, Serialize)]
struct VersionRow {
    newest: VersionItem,
    older: Vec<VersionItem>,
}

/// Versions d'un même fichier (« devis.pdf », « devis (1).pdf »…) au contenu différent : dans
/// le dossier choisi ou dans tous les dossiers habituels. Lecture seule.
#[tauri::command(async)]
fn versions(
    state: tauri::State<'_, AppState>,
    root: Option<String>,
) -> Result<Found<VersionRow>, String> {
    find_versions(&state, root.as_deref())
}

fn find_versions(state: &AppState, root: Option<&str>) -> Result<Found<VersionRow>, String> {
    let (root, roots) = scope(state, root)?;
    let rules = state.rules()?;
    let cloud = NativeCloud;
    let (groups, complete) = analysis::versions_in(
        &roots,
        &rules,
        &cloud,
        Some(std::time::Instant::now() + SUGGESTION_BUDGET),
    );
    let proposals = groups
        .iter()
        .flat_map(|g| &g.older)
        .map(|(path, _)| Proposal {
            action: Action::Trash {
                path: path.clone(),
                identity: None,
            },
            origin: Origin::User,
        })
        .collect();
    let checked = review(
        &root,
        proposals,
        &policy_context(&rules, &cloud),
        Consent::ValidatedTwice,
    );
    let refusals: HashMap<PathBuf, String> = checked
        .refused
        .iter()
        .map(|r| (r.proposal.action.path().to_path_buf(), r.reason.short()))
        .collect();
    let item = |path: &Path, identity: &FileIdentity| VersionItem {
        path: relative(&root, path),
        modified: identity.modified.map_or_else(
            || "-".into(),
            |(secs, _)| day(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs)),
        ),
        size: identity.size,
        refused: refusals.get(path).cloned(),
    };
    let rows = groups
        .iter()
        .map(|g| {
            let newest = std::fs::symlink_metadata(&g.newest)
                .map(|m| FileIdentity::of(&m))
                .map(|identity| item(&g.newest, &identity))
                .unwrap_or_else(|_| VersionItem {
                    path: relative(&root, &g.newest),
                    modified: "-".into(),
                    size: 0,
                    refused: None,
                });
            VersionRow {
                newest: VersionItem {
                    refused: None,
                    ..newest
                },
                older: g.older.iter().map(|(p, id)| item(p, id)).collect(),
            }
        })
        .collect();
    Ok(Found {
        root: root.to_string_lossy().into_owned(),
        scope: scope_names(&root, &roots),
        complete,
        rows,
    })
}

/// Documents sensibles qui traînent (RIB, pièces d'identité, impôts, mots de passe…) : dans
/// le dossier choisi, ou sinon dans tous les dossiers habituels.
#[tauri::command(async)]
fn sensitive(
    state: tauri::State<'_, AppState>,
    root: Option<String>,
) -> Result<Found<Item>, String> {
    let (root, roots) = scope(&state, root.as_deref())?;
    let rules = state.rules()?;
    let (found, complete) = analysis::sensitive_in(
        &roots,
        &rules,
        &NativeCloud,
        Some(std::time::Instant::now() + SUGGESTION_BUDGET),
    );
    Ok(Found {
        root: root.to_string_lossy().into_owned(),
        scope: scope_names(&root, &roots),
        complete,
        rows: found
            .into_iter()
            .map(|f| Item {
                path: relative(&root, &f.path),
                detail: match f.kind {
                    analysis::Sensitive::Iban => "IBAN valide (clé de contrôle vérifiée)".into(),
                    analysis::Sensitive::CardNumber => "numéro de carte valide (Luhn)".into(),
                    analysis::Sensitive::Secret => "mot de passe ou clé d'API".into(),
                    analysis::Sensitive::Named(label) => {
                        format!("{label}, d'après le nom du fichier")
                    }
                },
            })
            .collect(),
    })
}

#[derive(Debug, Serialize)]
struct TidyRow {
    path: String,
    name: String,
    files: usize,
}

/// Dossiers habituels qui ont des fichiers en vrac à ranger, du plus encombré au moins.
#[tauri::command(async)]
fn tidy_suggestions(state: tauri::State<'_, AppState>) -> Result<Vec<TidyRow>, String> {
    let home = resolve_root(&state, "~")?;
    let rules = state.rules()?;
    let learning = state.learning()?;
    let mut rows: Vec<TidyRow> = analysis::usual_folders(&home)
        .into_iter()
        .filter_map(|dir| {
            let report = scan(&dir, &rules, Depth::TopLevel).ok()?;
            let plan =
                organizer_core::plan::propose_learned(&report, Scheme::ByType, &rules, &learning);
            (!plan.moves.is_empty()).then(|| TidyRow {
                name: relative(&home, &dir),
                path: dir.to_string_lossy().into_owned(),
                files: plan.moves.len(),
            })
        })
        .collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.files));
    Ok(rows)
}

#[derive(Debug, Serialize)]
struct DiskDto {
    total: u64,
    files: usize,
    largest_files: Vec<(String, u64)>,
    largest_folders: Vec<(String, u64)>,
    by_type: Vec<(String, u64)>,
}

/// Ce qui occupe la place, mesuré.
#[tauri::command(async)]
fn disk(state: tauri::State<'_, AppState>, root: String) -> Result<DiskDto, String> {
    let root = resolve_root(&state, &root)?;
    let rules = state.rules()?;
    let usage = analysis::disk_usage(&root, &rules).map_err(|e| e.to_string())?;
    let rel = |items: Vec<(PathBuf, u64)>| {
        items
            .into_iter()
            .map(|(p, b)| (relative(&root, &p), b))
            .collect()
    };
    Ok(DiskDto {
        total: usage.total,
        files: usage.files,
        largest_files: rel(usage.largest_files),
        largest_folders: rel(usage.largest_folders),
        by_type: usage.by_type,
    })
}

#[derive(Debug, Serialize)]
struct SpaceRow {
    name: String,
    path: String,
    bytes: u64,
    files: u64,
    is_dir: bool,
    hidden: bool,
    complete: bool,
    protected: bool,
}

#[derive(Debug, Serialize)]
struct SpaceDto {
    path: String,
    parent: Option<String>,
    home: String,
    total: u64,
    entries: Vec<SpaceRow>,
    complete: bool,
}

/// Ce qui prend de la place dans `path` (le dossier personnel si rien n'est donné), élément
/// par élément. Lecture seule ; mesure arrêtée au bout de 40 secondes.
#[tauri::command(async)]
fn space(state: tauri::State<'_, AppState>, path: Option<String>) -> Result<SpaceDto, String> {
    let dir = resolve_root(&state, path.as_deref().unwrap_or("~"))?;
    if !dir.is_dir() {
        return Err(format!("{} n'est pas un dossier", dir.display()));
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(40);
    let entries = analysis::space_by_child(&dir, &state.rules()?, Some(deadline))
        .map_err(|e| format!("Dossier illisible : {e}"))?;
    let name = |p: &Path| {
        p.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    Ok(SpaceDto {
        path: dir.to_string_lossy().into_owned(),
        parent: dir.parent().map(|p| p.to_string_lossy().into_owned()),
        home: state.home.clone(),
        total: entries.iter().map(|e| e.bytes).sum(),
        complete: entries.iter().all(|e| e.complete),
        entries: entries
            .into_iter()
            .map(|e| SpaceRow {
                hidden: name(&e.path).starts_with('.'),
                name: name(&e.path),
                path: e.path.to_string_lossy().into_owned(),
                bytes: e.bytes,
                files: e.files,
                is_dir: e.is_dir,
                complete: e.complete,
                protected: e.protected,
            })
            .collect(),
    })
}

/// Recherche par mots, sans réseau.
#[tauri::command(async)]
fn search(
    state: tauri::State<'_, AppState>,
    root: Option<String>,
    query: String,
) -> Result<Found<Item>, String> {
    if query.trim().is_empty() {
        return Err("Tape ce que tu cherches.".into());
    }
    let (root, roots) = scope(&state, root.as_deref())?;
    let rules = state.rules()?;
    let mut hits = Vec::new();
    for dir in &roots {
        match analysis::search(dir, &rules, &query) {
            Ok(found) => hits.extend(found),
            Err(error) if roots.len() == 1 => return Err(error.to_string()),
            Err(_) => {}
        }
    }
    hits.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    hits.truncate(50);
    Ok(Found {
        root: root.to_string_lossy().into_owned(),
        scope: scope_names(&root, &roots),
        complete: true,
        rows: hits
            .into_iter()
            .map(|(p, score)| Item {
                path: relative(&root, &p),
                detail: format!("pertinence {score}"),
            })
            .collect(),
    })
}

/// Fichiers téléchargés depuis un site, d'après l'adresse que macOS note au téléchargement
/// (index Spotlight, tout le Mac), du plus récent au plus ancien. Lecture seule.
#[tauri::command(async)]
fn search_origin(state: tauri::State<'_, AppState>, site: String) -> Result<Found<Item>, String> {
    let site = site.trim();
    if site.chars().count() < 2 {
        return Err(
            "Tape le nom ou l'adresse du site, par exemple « caf » ou « impots.gouv.fr ».".into(),
        );
    }
    let home = resolve_root(&state, "~")?;
    let rules = state.rules()?;
    let tools = organizer_core::assistant::Toolbox {
        root: None,
        rules: &rules,
        history: Vec::new(),
        left: Vec::new(),
        spotlight: &organizer_os::SystemSpotlight,
        disks: Vec::new(),
    };
    Ok(Found {
        root: home.to_string_lossy().into_owned(),
        scope: Vec::new(),
        complete: true,
        rows: tools
            .find_by_origin(site)
            .into_iter()
            .map(|f| Item {
                path: f.path.to_string_lossy().into_owned(),
                detail: f.detail,
            })
            .collect(),
    })
}

/// Dossier personnel (pour afficher « ~ » au lieu du chemin complet) et dossier des
/// téléchargements (suggéré pour la surveillance des nouveaux fichiers).
#[derive(Debug, Serialize)]
struct PlacesDto {
    home: String,
    downloads: Option<String>,
}

/// Où sont le dossier personnel et les téléchargements.
#[tauri::command]
fn places(state: tauri::State<'_, AppState>) -> PlacesDto {
    let home = PathBuf::from(&state.home);
    PlacesDto {
        downloads: downloads_dir(&home).map(|p| p.to_string_lossy().into_owned()),
        home: state.home.clone(),
    }
}

/// Une action demandée par l'interface ; elle passe par les politiques comme les autres.
#[derive(Debug, Deserialize)]
struct ActRequest {
    kind: String,
    path: String,
    to: Option<String>,
}

#[derive(Debug, Serialize)]
struct ActDto {
    done: Vec<Item>,
    failed: Vec<Item>,
    refused: Vec<Item>,
    needs_second_confirmation: bool,
}

/// Exécute des corbeilles, archivages ou déplacements choisis dans une analyse.
#[tauri::command(async)]
fn act(
    state: tauri::State<'_, AppState>,
    root: String,
    actions: Vec<ActRequest>,
    twice: bool,
) -> Result<ActDto, String> {
    act_on(&state, &root, actions, twice)
}

fn act_on(
    state: &AppState,
    root: &str,
    actions: Vec<ActRequest>,
    twice: bool,
) -> Result<ActDto, String> {
    if actions.is_empty() {
        return Err("Aucun élément sélectionné.".into());
    }
    let root = resolve_root(state, root)?;
    // Le dossier personnel et ses dossiers principaux (Bureau, Documents…) ne partent jamais
    // à la corbeille ni en archive, même choisis à la main.
    let home = resolve_root(state, "~")?;
    let mut main_folders = analysis::account_folders(&home);
    main_folders.push(home.clone());
    let mut kept_out: Vec<Item> = Vec::new();
    // Disparus entre l'affichage et le clic : signalés un par un, le reste du lot continue.
    let mut vanished: Vec<Item> = Vec::new();
    let mut proposals = Vec::new();
    for request in actions {
        let path = root.join(&request.path);
        if matches!(request.kind.as_str(), "trash" | "archive")
            && path
                .canonicalize()
                .is_ok_and(|p| main_folders.iter().any(|m| m == &p))
        {
            kept_out.push(Item {
                path: request.path.clone(),
                detail: "dossier principal de ton compte : jamais à la corbeille".into(),
            });
            continue;
        }
        let action = match request.kind.as_str() {
            "trash" => Action::Trash {
                path,
                identity: None,
            },
            "archive" => Action::Archive { folder: path },
            "move" => {
                let to = root.join(request.to.as_deref().ok_or("Destination manquante.")?);
                let identity = match std::fs::symlink_metadata(&path) {
                    Ok(meta) => FileIdentity::of(&meta),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        vanished.push(Item {
                            path: request.path.clone(),
                            detail: "introuvable : déplacé, renommé ou supprimé entre-temps".into(),
                        });
                        continue;
                    }
                    Err(error) => return Err(format!("{} : {error}", request.path)),
                };
                Action::Move {
                    from: path,
                    to,
                    identity,
                }
            }
            other => return Err(format!("Action inconnue : {other}")),
        };
        proposals.push(Proposal {
            action,
            origin: Origin::User,
        });
    }
    if proposals.is_empty() {
        return Ok(ActDto {
            done: Vec::new(),
            failed: vanished,
            refused: kept_out,
            needs_second_confirmation: false,
        });
    }
    let rules = state.rules()?;
    let cloud = NativeCloud;
    let consent = if twice {
        Consent::ValidatedTwice
    } else {
        Consent::Validated
    };
    let checked = review(&root, proposals, &policy_context(&rules, &cloud), consent);
    let needs_second_confirmation = checked.refused.iter().any(|r| {
        matches!(
            r.reason,
            organizer_core::policy::PolicyReason::NeedsSecondConfirmation { .. }
        )
    });
    let mut refused: Vec<Item> = checked
        .refused
        .iter()
        .map(|r| Item {
            path: relative(&root, r.proposal.action.path()),
            detail: match &r.suggestion {
                Some(Action::Archive { .. }) => {
                    format!("{} - proposé à la place : archiver", r.reason)
                }
                _ => r.reason.to_string(),
            },
        })
        .collect();
    refused.extend(kept_out);
    let mut guard = state
        .journal
        .lock()
        .map_err(|_| "journal indisponible".to_owned())?;
    let journal = guard.as_mut().map_err(|error| error.clone())?;
    let report = if checked.approved.actions().is_empty() {
        None
    } else {
        Some(
            exec::execute(journal, &rules, &NativeTrash, checked.approved)
                .map_err(|e| e.to_string())?,
        )
    };
    let mut done = Vec::new();
    let mut failed = vanished;
    if let Some(report) = report {
        done.extend(report.moved.iter().map(|m| Item {
            path: relative(&root, &m.from),
            detail: format!("rangé dans {}", relative(&root, &m.to)),
        }));
        done.extend(
            report
                .archives
                .iter()
                .map(|(folder, archive, summary)| Item {
                    path: relative(&root, folder),
                    detail: format!(
                        "archivé dans {} ({} fichiers vérifiés)",
                        relative(&root, archive),
                        summary.files
                    ),
                }),
        );
        done.extend(report.trashed.iter().map(|t| Item {
            path: relative(&root, &t.original),
            detail: "mis à la corbeille".into(),
        }));
        failed.extend(report.failed.iter().map(|f| Item {
            path: relative(&root, &f.from),
            detail: f.error.to_string(),
        }));
    }
    Ok(ActDto {
        done,
        failed,
        refused,
        needs_second_confirmation,
    })
}

#[derive(Debug, Serialize)]
struct HealthDto {
    sensors: Vec<(String, f32)>,
    cpu_percent: f32,
    memory_used: u64,
    memory_total: u64,
    top_processes: Vec<(String, f32)>,
    batteries: Vec<(f32, f32, Option<u32>)>,
    disks: Vec<(String, u64, u64)>,
}

/// Santé de la machine, en lecture seule.
#[tauri::command(async)]
fn health() -> HealthDto {
    let h = organizer_os::health::snapshot();
    HealthDto {
        sensors: h
            .sensors
            .into_iter()
            .map(|s| (s.label, s.celsius))
            .collect(),
        cpu_percent: h.cpu_percent,
        memory_used: h.memory_used,
        memory_total: h.memory_total,
        top_processes: h.top_processes,
        batteries: h
            .batteries
            .into_iter()
            .map(|b| (b.charge_percent, b.health_percent, b.cycles))
            .collect(),
        disks: h
            .disks
            .into_iter()
            .map(|d| (d.name, d.available, d.total))
            .collect(),
    }
}

/// Surveille les nouveaux fichiers de `root` (remplace une surveillance en cours).
#[tauri::command(async)]
fn watch_start(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    root: String,
) -> Result<(), String> {
    let root = resolve_root(&state, &root)?;
    let rules = state.rules()?;
    if let Some(reason) = rules.check(&root.to_string_lossy()) {
        return Err(format!(
            "{} ne peut pas être surveillé : {reason}",
            root.display()
        ));
    }
    let watcher =
        watch::start(app, root, rules, state.learning_path.clone()).map_err(|e| e.to_string())?;
    *state
        .watcher
        .lock()
        .map_err(|_| "état interne indisponible".to_owned())? = Some(watcher);
    Ok(())
}

/// Arrête la surveillance.
#[tauri::command]
fn watch_stop(state: tauri::State<'_, AppState>) -> Result<(), String> {
    *state
        .watcher
        .lock()
        .map_err(|_| "état interne indisponible".to_owned())? = None;
    Ok(())
}

#[derive(Debug, Serialize)]
struct LearningDto {
    rules: Vec<(Option<String>, Option<String>, String)>,
    examples: Vec<(String, String)>,
}

fn learning_dto(learning: &Learning) -> LearningDto {
    LearningDto {
        rules: learning
            .rules
            .iter()
            .map(|r| {
                (
                    r.name_contains.clone(),
                    r.extension.clone(),
                    r.folder.clone(),
                )
            })
            .collect(),
        examples: learning
            .examples
            .iter()
            .map(|e| (e.name.clone(), e.folder.clone()))
            .collect(),
    }
}

/// Règles et exemples appris : consultables, effaçables.
#[tauri::command]
fn learning_get(state: tauri::State<'_, AppState>) -> Result<LearningDto, String> {
    Ok(learning_dto(&state.learning()?))
}

/// Ajoute une règle « si … alors ranger dans … ».
#[tauri::command]
fn rule_add(
    state: tauri::State<'_, AppState>,
    name_contains: Option<String>,
    extension: Option<String>,
    folder: String,
) -> Result<LearningDto, String> {
    let mut learning = state.learning()?;
    learning.add_rule(UserRule {
        name_contains,
        extension,
        folder,
    })?;
    state.save_learning(&learning)?;
    Ok(learning_dto(&learning))
}

/// Retire une règle de l'utilisateur.
#[tauri::command]
fn rule_remove(state: tauri::State<'_, AppState>, index: usize) -> Result<LearningDto, String> {
    let mut learning = state.learning()?;
    if index < learning.rules.len() {
        learning.rules.remove(index);
    }
    state.save_learning(&learning)?;
    Ok(learning_dto(&learning))
}

/// Oublie un exemple appris.
#[tauri::command]
fn example_remove(state: tauri::State<'_, AppState>, index: usize) -> Result<LearningDto, String> {
    let mut learning = state.learning()?;
    if index < learning.examples.len() {
        learning.examples.remove(index);
    }
    state.save_learning(&learning)?;
    Ok(learning_dto(&learning))
}

#[derive(Debug, Serialize)]
struct MonthDto {
    month: String,
    moved: usize,
    trashed: usize,
    archived: usize,
    undone: usize,
}

/// Bilan mois par mois, calculé à partir du journal.
#[tauri::command(async)]
fn summary(state: tauri::State<'_, AppState>) -> Result<Vec<MonthDto>, String> {
    let guard = state
        .journal
        .lock()
        .map_err(|_| "journal indisponible".to_owned())?;
    let journal = guard.as_ref().map_err(|error| error.clone())?;
    Ok(exec::monthly_summary(journal)
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|m| MonthDto {
            month: m.month,
            moved: m.moved,
            trashed: m.trashed,
            archived: m.archived,
            undone: m.undone,
        })
        .collect())
}

fn open_journal(app: &tauri::AppHandle) -> Result<Journal, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Journal::open(&dir.join("journal.jsonl")).map_err(|e| e.to_string())
}

/// Démarre l'application.
pub fn run() {
    let built = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(fans::FanState::default())
        .setup(|app| {
            let home = app
                .path()
                .home_dir()
                .ok()
                .and_then(|h| h.canonicalize().ok())
                .map(|h| h.to_string_lossy().into_owned())
                .unwrap_or_default();
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| PathBuf::from("."));
            app.manage(AppState {
                journal: Mutex::new(open_journal(app.handle())),
                learning_path: data_dir.join("apprentissage.json"),
                data_dir,
                watcher: Mutex::new(None),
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
            create_demo,
            forgotten,
            old_downloads,
            work_sessions,
            empty_folders,
            duplicates,
            versions,
            tidy_suggestions,
            sensitive,
            disk,
            space,
            search,
            search_origin,
            places,
            act,
            health,
            watch_start,
            watch_stop,
            learning_get,
            rule_add,
            rule_remove,
            example_remove,
            summary,
            assistant::ask,
            assistant::assistant_settings,
            assistant::assistant_configure,
            assistant::assistant_forget_key,
            assistant::history,
            assistant::reveal,
            assistant::open_path,
            backup::backup_status,
            storage::system_data,
            icloud::icloud_status,
            icloud::icloud_download,
            disks::disks_status,
            disks::disk_catalog,
            disks::disk_forget,
            disks::disk_search,
            papers::papers_status,
            papers::papers_scan,
            papers::paper_set_date,
            papers::paper_reminder,
            traces::traces_inspect,
            traces::traces_clean,
            kits::kit_find,
            kits::kit_build,
            privacy::privacy_overview,
            privacy::erase_my_data,
            privacy::export_my_data,
            fans::fans_read,
            fans::mac_glance,
            fans::fans_set,
            fans::fans_auto
        ])
        .build(tauri::generate_context!());
    match built {
        // À la fermeture, le ventilateur est rendu au mode automatique du constructeur.
        Ok(app) => app.run(|handle, event| {
            if let tauri::RunEvent::Exit = event {
                fans::shutdown(handle);
            }
        }),
        Err(error) => {
            eprintln!("organizer : l'application n'a pas pu démarrer : {error}");
            std::process::exit(1);
        }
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

    /// État de l'app sur un dossier temporaire : `home` sert de dossier personnel, les
    /// données de l'app vont dans `home/.donnees` (caché, donc jamais proposé).
    pub(crate) fn test_state(home: &Path) -> Result<AppState, Box<dyn std::error::Error>> {
        let data_dir = home.join(".donnees");
        std::fs::create_dir_all(&data_dir)?;
        Ok(AppState {
            journal: Mutex::new(
                Journal::open(&data_dir.join("journal.jsonl")).map_err(|e| e.to_string()),
            ),
            learning_path: data_dir.join("apprentissage.json"),
            data_dir,
            watcher: Mutex::new(None),
            previews: Mutex::new(HashMap::new()),
            next_preview: AtomicU64::new(1),
            home: home.to_string_lossy().into_owned(),
        })
    }

    fn temp_home() -> Result<(tempfile::TempDir, PathBuf), Box<dyn std::error::Error>> {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let home = dir.path().canonicalize()?;
        Ok((dir, home))
    }

    // Bug : une destination corrigée invalide (« ../dehors ») consommait l'aperçu ; il fallait
    // relancer l'analyse et refaire tous les décochages.
    #[test]
    fn an_invalid_corrected_folder_keeps_the_preview() -> Result<(), Box<dyn std::error::Error>> {
        let (_dir, home) = temp_home()?;
        let root = home.join("Bureau");
        std::fs::create_dir(&root)?;
        std::fs::write(root.join("facture-octobre.pdf"), "x")?;
        let state = test_state(&home)?;
        let dto = preview_folder(&state, root.to_string_lossy().into_owned(), false)?;
        assert_eq!(dto.moves.len(), 1);

        let refused = apply_preview(&state, dto.id, vec![0], vec![(0, "../dehors".into())]);
        assert!(refused.is_err_and(|e| e.contains("../dehors")));
        assert!(root.join("facture-octobre.pdf").exists(), "rien n'a bougé");

        // Le même aperçu s'applique ensuite avec une destination valide.
        let done = apply_preview(&state, dto.id, vec![0], vec![(0, "Cours IUT".into())])?;
        assert_eq!(done.moved.len(), 1);
        assert!(root.join("Cours IUT/facture-octobre.pdf").exists());
        Ok(())
    }

    // Bug : « Tout ranger » (nouveaux fichiers) échouait en bloc, avec le message anglais de
    // l'OS, si un seul fichier avait été renommé ou supprimé entre-temps.
    #[test]
    fn a_vanished_file_does_not_block_the_rest_of_the_batch()
    -> Result<(), Box<dyn std::error::Error>> {
        let (_dir, home) = temp_home()?;
        let root = home.join("Downloads");
        std::fs::create_dir(&root)?;
        std::fs::write(root.join("facture.pdf"), "x")?;
        let state = test_state(&home)?;
        let request = |name: &str| ActRequest {
            kind: "move".into(),
            path: name.into(),
            to: Some(format!("Factures/{name}")),
        };
        let dto = act_on(
            &state,
            &root.to_string_lossy(),
            vec![request("disparu.pdf"), request("facture.pdf")],
            false,
        )?;
        assert_eq!(dto.done.len(), 1);
        assert!(root.join("Factures/facture.pdf").exists());
        assert_eq!(dto.failed.len(), 1);
        assert_eq!(dto.failed[0].path, "disparu.pdf");
        assert!(dto.failed[0].detail.contains("introuvable"));
        Ok(())
    }

    // Bug : les copies que les politiques refusent (photo, papier, code, fichier récent)
    // étaient cochées d'office ; « Mettre à la corbeille » donnait « 0 action effectuée ».
    #[test]
    fn duplicates_say_upfront_which_copies_the_policies_keep()
    -> Result<(), Box<dyn std::error::Error>> {
        let (_dir, home) = temp_home()?;
        for folder in ["Documents", "Downloads"] {
            std::fs::create_dir(home.join(folder))?;
        }
        std::fs::write(home.join("Documents/IMG_1000.jpg"), "photo")?;
        std::fs::write(home.join("Downloads/IMG_1000.jpg"), "photo")?;
        let state = test_state(&home)?;
        let found = find_duplicates(&state, None)?;
        assert_eq!(found.rows.len(), 1);
        let row = &found.rows[0];
        assert_eq!(row.copies.len(), 1);
        assert_eq!(row.refused.len(), 1);
        assert_eq!(row.refused[0].path, row.copies[0]);
        assert!(row.refused[0].detail.contains("jamais à la corbeille"));
        assert!(!row.refused[0].detail.contains(&*home.to_string_lossy()));
        Ok(())
    }

    // Vieux téléchargements : trouvés seuls, et ce que les politiques garderont (une photo)
    // est annoncé avant tout clic.
    #[test]
    fn old_downloads_say_upfront_what_the_policies_keep() -> Result<(), Box<dyn std::error::Error>>
    {
        let (_dir, home) = temp_home()?;
        let downloads = home.join("Downloads");
        std::fs::create_dir(&downloads)?;
        std::fs::write(downloads.join("installeur.dmg"), "dmg")?;
        std::fs::write(downloads.join("IMG_0001.jpg"), "photo")?;
        let state = test_state(&home)?;
        // « Maintenant » = dans deux ans : les deux fichiers sont vieux.
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(730 * 86_400);
        let found = find_old_downloads(&state, 3, later)?;
        let row = |name: &str| found.rows.iter().find(|r| r.path == name);
        assert_eq!(row("installeur.dmg").map(|r| r.kind), Some("installer"));
        assert!(
            row("IMG_0001.jpg")
                .and_then(|r| r.refused.as_deref())
                .is_some_and(|why| why.contains("jamais à la corbeille"))
        );
        assert!(find_old_downloads(&state, 0, later).is_err());
        Ok(())
    }

    // Versions d'un même fichier : la plus récente est gardée, l'autre est proposée avec ce
    // que les politiques en disent (ici : trop récente pour la corbeille).
    #[test]
    fn versions_keep_the_newest_and_say_what_the_policies_keep()
    -> Result<(), Box<dyn std::error::Error>> {
        let (_dir, home) = temp_home()?;
        let downloads = home.join("Downloads");
        std::fs::create_dir(&downloads)?;
        let write = |name: &str, text: &str, days: u64| -> std::io::Result<()> {
            let path = downloads.join(name);
            std::fs::write(&path, text)?;
            let then = std::time::SystemTime::now() - std::time::Duration::from_secs(days * 86_400);
            std::fs::File::options()
                .write(true)
                .open(&path)?
                .set_modified(then)
        };
        write("devis.pdf", "première version", 3)?;
        write("devis (1).pdf", "version corrigée", 1)?;
        let state = test_state(&home)?;
        let found = find_versions(&state, None)?;
        assert_eq!(found.rows.len(), 1);
        assert_eq!(found.rows[0].newest.path, "Downloads/devis (1).pdf");
        assert_eq!(found.rows[0].older.len(), 1);
        assert_eq!(found.rows[0].older[0].path, "Downloads/devis.pdf");
        assert!(found.rows[0].older[0].refused.is_some());
        Ok(())
    }

    #[test]
    fn work_sessions_are_found_in_the_usual_folders() -> Result<(), Box<dyn std::error::Error>> {
        let (_dir, home) = temp_home()?;
        std::fs::create_dir(home.join("Documents"))?;
        std::fs::write(home.join("Documents/rapport.docx"), "x")?;
        std::fs::write(home.join("Documents/annexes.pdf"), "x")?;
        let state = test_state(&home)?;
        let found = find_work_sessions(&state, 14, std::time::SystemTime::now())?;
        assert_eq!(found.rows.len(), 1);
        assert_eq!(found.rows[0].files.len(), 2);
        assert!(
            found.rows[0]
                .files
                .iter()
                .all(|f| f.shown.starts_with("Documents/"))
        );
        assert!(find_work_sessions(&state, 0, std::time::SystemTime::now()).is_err());
        Ok(())
    }

    // Bug : annuler un dossier constitué affichait « 0 éléments revenus à leur place » ; les
    // copies retirées (mises à la corbeille par l'annulation) n'étaient pas rapportées.
    #[test]
    fn an_undo_reports_what_it_put_in_the_trash() {
        let report = BatchReport {
            batch: 2,
            moved: Vec::new(),
            failed: Vec::new(),
            kept_dirs: Vec::new(),
            trashed: vec![organizer_core::trash::TrashedItem {
                original: PathBuf::from("/k/Desktop/Dossier de location - 2026-10-26/01 - RIB.pdf"),
                in_trash: None,
                os_id: None,
                identity: None,
                at_unix: 0,
            }],
            archives: Vec::new(),
            copied: Vec::new(),
        };
        let dto = result_dto(Path::new(""), &report, Vec::new(), Vec::new());
        assert!(dto.moved.is_empty());
        assert_eq!(
            dto.removed,
            vec!["/k/Desktop/Dossier de location - 2026-10-26/01 - RIB.pdf".to_owned()]
        );
    }

    #[test]
    fn relative_paths_never_leak_the_full_root() {
        assert_eq!(
            relative(Path::new("/r"), Path::new("/r/Documents/a.pdf")),
            "Documents/a.pdf"
        );
    }
}
