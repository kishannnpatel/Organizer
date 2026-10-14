//! Espace Photographe (PLAN §10), côté application : des commandes fines qui délèguent au
//! cœur (`organizer_core::photo`).
//!
//! - P1 : règles d'utilisation (version et date d'acceptation).
//! - P2 : mot de passe, coffre chiffré, verrouillage. La clé de données ne quitte jamais ce
//!   processus : l'interface ne reçoit que « verrouillé / déverrouillé ». Verrouillage après
//!   l'inactivité choisie, à la mise en veille (détectée par un saut de l'horloge murale que
//!   l'horloge monotone ne voit pas) et à la fermeture de l'app (clé effacée de la mémoire).

use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use organizer_core::photo::import::{self, ImportIndex, Kind};
use organizer_core::photo::lock::{DataKey, KdfParams, Lock, LockError, MIN_PASSWORD_CHARS};
use organizer_core::photo::rules::{self, Acceptance};
use organizer_core::photo::vault::Vault;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use zeroize::Zeroizing;

use crate::AppState;

/// Durées de verrouillage automatique proposées, en minutes.
const AUTO_LOCK_CHOICES: [u32; 5] = [5, 10, 15, 30, 60];
const DEFAULT_AUTO_LOCK: u32 = 10;
/// Période de surveillance de l'inactivité et de la veille.
const WATCH_EVERY: Duration = Duration::from_secs(5);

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

/// État de l'espace pour l'interface.
#[derive(Debug, Serialize)]
pub struct PhotoStatus {
    rules: RulesStatus,
    has_password: bool,
    unlocked: bool,
    /// Secondes à attendre avant un nouvel essai (après plusieurs échecs).
    wait_secs: u64,
    failures: u32,
    min_chars: usize,
    /// Verrouillage automatique (minutes) ; connu seulement une fois déverrouillé (chiffré).
    auto_lock_minutes: Option<u32>,
}

#[derive(Serialize, Deserialize)]
struct Settings {
    auto_lock_minutes: u32,
    /// Dossier où l'import range les séances (`~/Pictures/Photos` par défaut).
    #[serde(default)]
    import_dest: Option<String>,
    /// Dernières séances ouvertes ou importées (chiffré : les noms de séances sont privés).
    #[serde(default)]
    recent: Vec<String>,
    /// Emplacements de sauvegarde déclarés (P15).
    #[serde(default)]
    backups: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            auto_lock_minutes: DEFAULT_AUTO_LOCK,
            import_dest: None,
            recent: Vec::new(),
            backups: Vec::new(),
        }
    }
}

struct Session {
    key: DataKey,
    last_activity: Instant,
    auto_lock: Duration,
    generation: u64,
}

/// Espace déverrouillé (ou non), partagé entre les commandes et la surveillance.
#[derive(Default)]
pub struct PhotoState {
    session: Mutex<Option<Session>>,
    generation: Mutex<u64>,
}

fn guard(state: &PhotoState) -> std::sync::MutexGuard<'_, Option<Session>> {
    state.session.lock().unwrap_or_else(|p| p.into_inner())
}

fn space_dir(state: &AppState) -> std::path::PathBuf {
    state.data_dir.join("photo")
}

fn rules_path(state: &AppState) -> std::path::PathBuf {
    space_dir(state).join("regles.json")
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn rules_status(state: &AppState) -> RulesStatus {
    let accepted = rules::load(&rules_path(state));
    RulesStatus {
        version: rules::CURRENT_VERSION,
        needs: rules::needs_acceptance(accepted.as_ref()),
        accepted,
    }
}

fn status(state: &AppState, photo: &PhotoState) -> PhotoStatus {
    let lock = Lock::new(&space_dir(state));
    let session = guard(photo);
    PhotoStatus {
        rules: rules_status(state),
        has_password: lock.has_password(),
        unlocked: session.is_some(),
        wait_secs: lock.wait_secs(now_unix()),
        failures: lock.failures(),
        min_chars: MIN_PASSWORD_CHARS,
        auto_lock_minutes: session
            .as_ref()
            .map(|s| (s.auto_lock.as_secs() / 60) as u32),
    }
}

/// Pourquoi verrouiller maintenant : inactivité trop longue, ou mise en veille (l'horloge
/// murale a avancé nettement plus que l'horloge monotone, qui s'arrête pendant la veille).
pub fn lock_reason(
    idle: Duration,
    auto_lock: Duration,
    wall_gap: Duration,
    mono_gap: Duration,
) -> Option<&'static str> {
    if wall_gap > mono_gap + Duration::from_secs(30) {
        Some("Espace verrouillé : le Mac s'est mis en veille.")
    } else if idle >= auto_lock {
        Some("Espace verrouillé après une période d'inactivité.")
    } else {
        None
    }
}

/// Surveille une session : la verrouille (clé effacée) après l'inactivité choisie ou une veille.
fn watch(app: AppHandle, generation: u64) {
    std::thread::spawn(move || {
        let mut wall = SystemTime::now();
        let mut mono = Instant::now();
        loop {
            std::thread::sleep(WATCH_EVERY);
            let wall_gap = wall.elapsed().unwrap_or_default();
            let mono_gap = mono.elapsed();
            wall = SystemTime::now();
            mono = Instant::now();
            let Some(photo) = app.try_state::<PhotoState>() else {
                return;
            };
            let mut session = guard(&photo);
            let Some(current) = session.as_ref().filter(|s| s.generation == generation) else {
                return;
            };
            let reason = lock_reason(
                current.last_activity.elapsed(),
                current.auto_lock,
                wall_gap,
                mono_gap,
            );
            if let Some(reason) = reason {
                *session = None;
                drop(session);
                let _ = app.emit("photo-verrou", reason);
                return;
            }
        }
    });
}

fn read_settings(state: &AppState, key: &DataKey) -> Settings {
    Vault::new(&Lock::new(&space_dir(state)).vault_dir(), key)
        .read("reglages")
        .and_then(|bytes| serde_json::from_slice::<Settings>(&bytes).ok())
        .unwrap_or_default()
}

fn write_settings(state: &AppState, key: &DataKey, settings: &Settings) -> Result<(), String> {
    let bytes = serde_json::to_vec(settings).map_err(|e| e.to_string())?;
    Vault::new(&Lock::new(&space_dir(state)).vault_dir(), key)
        .write("reglages", &bytes)
        .map_err(|e| e.to_string())
}

fn open_session(app: &AppHandle, state: &AppState, photo: &PhotoState, key: DataKey) {
    let minutes = Some(read_settings(state, &key).auto_lock_minutes)
        .filter(|m| AUTO_LOCK_CHOICES.contains(m))
        .unwrap_or(DEFAULT_AUTO_LOCK);
    let generation = {
        let mut counter = photo.generation.lock().unwrap_or_else(|p| p.into_inner());
        *counter += 1;
        *counter
    };
    *guard(photo) = Some(Session {
        key,
        last_activity: Instant::now(),
        auto_lock: Duration::from_secs(u64::from(minutes) * 60),
        generation,
    });
    watch(app.clone(), generation);
}

fn rules_first(state: &AppState) -> Result<(), String> {
    if rules_status(state).needs {
        Err("Accepte d'abord les règles d'utilisation de l'espace.".into())
    } else {
        Ok(())
    }
}

/// État des règles d'utilisation. Ne crée rien sur le disque (refuser ne laisse aucune trace).
#[tauri::command(async)]
pub fn photo_rules_status(state: tauri::State<'_, AppState>) -> RulesStatus {
    rules_status(&state)
}

/// Enregistre l'acceptation des règles affichées : leur version et la date, rien d'autre.
#[tauri::command(async)]
pub fn photo_rules_accept(
    state: tauri::State<'_, AppState>,
    version: u32,
) -> Result<RulesStatus, String> {
    rules::accept(&rules_path(&state), version, now_unix()).map_err(|e| e.to_string())?;
    Ok(rules_status(&state))
}

/// État complet de l'espace (règles, mot de passe, verrou).
#[tauri::command(async)]
pub fn photo_status(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
) -> PhotoStatus {
    status(&state, &photo)
}

/// Crée le mot de passe (après les règles) ; l'espace est alors déverrouillé.
#[tauri::command(async)]
pub fn photo_create(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
    password: String,
    confirm: String,
) -> Result<PhotoStatus, String> {
    let (password, confirm) = (Zeroizing::new(password), Zeroizing::new(confirm));
    rules_first(&state)?;
    if *password != *confirm {
        return Err("Les deux mots de passe ne sont pas identiques.".into());
    }
    let key = Lock::new(&space_dir(&state))
        .create(&password, KdfParams::APP)
        .map_err(|e| e.to_string())?;
    open_session(&app, &state, &photo, key);
    Ok(status(&state, &photo))
}

/// Déverrouille l'espace avec le mot de passe.
#[tauri::command(async)]
pub fn photo_unlock(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
    password: String,
) -> Result<PhotoStatus, String> {
    let password = Zeroizing::new(password);
    rules_first(&state)?;
    let key = Lock::new(&space_dir(&state))
        .unlock(&password, now_unix())
        .map_err(|e| e.to_string())?;
    open_session(&app, &state, &photo, key);
    Ok(status(&state, &photo))
}

/// Verrouille l'espace tout de suite (clé effacée de la mémoire).
#[tauri::command(async)]
pub fn photo_lock(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
) -> PhotoStatus {
    *guard(&photo) = None;
    status(&state, &photo)
}

/// Signe d'activité de l'utilisateur dans l'espace (repousse le verrouillage automatique).
#[tauri::command(async)]
pub fn photo_touch(photo: tauri::State<'_, PhotoState>) {
    touch(&photo);
}

/// Règle le verrouillage automatique (minutes), enregistré chiffré dans le coffre.
#[tauri::command(async)]
pub fn photo_set_auto_lock(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
    minutes: u32,
) -> Result<PhotoStatus, String> {
    if !AUTO_LOCK_CHOICES.contains(&minutes) {
        return Err("Durée de verrouillage non proposée.".into());
    }
    {
        let mut session = guard(&photo);
        let session = session.as_mut().ok_or("Déverrouille d'abord l'espace.")?;
        let mut settings = read_settings(&state, &session.key);
        settings.auto_lock_minutes = minutes;
        write_settings(&state, &session.key, &settings)?;
        session.auto_lock = Duration::from_secs(u64::from(minutes) * 60);
        session.last_activity = Instant::now();
    }
    Ok(status(&state, &photo))
}

const LOCKED: &str = "Déverrouille d'abord l'espace.";

/// Lit ou écrit dans le coffre de la session ouverte (erreur si l'espace est verrouillé).
fn with_key<T>(
    photo: &PhotoState,
    f: impl FnOnce(&DataKey) -> Result<T, String>,
) -> Result<T, String> {
    let session = guard(photo);
    let session = session.as_ref().ok_or(LOCKED)?;
    f(&session.key)
}

fn touch(photo: &PhotoState) {
    if let Some(session) = guard(photo).as_mut() {
        session.last_activity = Instant::now();
    }
}

// --- P3 : import depuis une carte -----------------------------------------------------

/// Une carte détectée.
#[derive(Debug, Serialize)]
pub struct CardDto {
    root: String,
    name: String,
}

/// Cartes d'appareil photo branchées (dossier `DCIM`), sous `/Volumes` sur macOS.
#[tauri::command(async)]
pub fn photo_cards() -> Vec<CardDto> {
    let volumes = if cfg!(target_os = "macos") {
        std::path::PathBuf::from("/Volumes")
    } else if cfg!(target_os = "linux") {
        std::path::PathBuf::from("/media")
    } else {
        return Vec::new();
    };
    import::find_cards(&volumes)
        .into_iter()
        .map(|c| CardDto {
            root: c.root.to_string_lossy().into_owned(),
            name: c.name,
        })
        .collect()
}

fn import_dest(state: &AppState, settings: &Settings) -> std::path::PathBuf {
    settings.import_dest.as_ref().map_or_else(
        || {
            std::path::PathBuf::from(&state.home)
                .join("Pictures")
                .join("Photos")
        },
        std::path::PathBuf::from,
    )
}

fn read_index(state: &AppState, key: &DataKey) -> ImportIndex {
    Vault::new(&Lock::new(&space_dir(state)).vault_dir(), key)
        .read("import-index")
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Aperçu d'un import (rien n'est copié).
#[derive(Debug, Serialize)]
pub struct ImportPlanDto {
    source: String,
    dest: String,
    to_copy: usize,
    already: usize,
    bytes: u64,
    raws: usize,
    images: usize,
    videos: usize,
    folders: Vec<String>,
}

fn source_dir(source: &str) -> Result<std::path::PathBuf, String> {
    let path = std::path::PathBuf::from(source);
    if path.is_absolute() && path.is_dir() {
        Ok(path)
    } else {
        Err("Carte ou dossier source introuvable.".into())
    }
}

fn make_plan(
    state: &AppState,
    key: &DataKey,
    source: &str,
    session: &str,
    utc_offset_minutes: i64,
) -> Result<(import::ImportPlan, std::path::PathBuf), String> {
    let source = source_dir(source)?;
    let dest = import_dest(state, &read_settings(state, key));
    let plan = import::plan(
        &source,
        &dest,
        session,
        utc_offset_minutes.clamp(-14 * 60, 14 * 60) * 60,
        &read_index(state, key),
    );
    Ok((plan, dest))
}

/// Prépare l'import d'une carte (ou d'un dossier) : ce qui sera copié, où, ce qui est ignoré.
#[tauri::command(async)]
pub fn photo_import_plan(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
    source: String,
    session: String,
    utc_offset_minutes: i64,
) -> Result<ImportPlanDto, String> {
    let (plan, dest) = with_key(&photo, |key| {
        make_plan(&state, key, &source, &session, utc_offset_minutes)
    })?;
    let to_copy: Vec<&import::Planned> = plan.to_copy().collect();
    let count = |kind: Kind| to_copy.iter().filter(|f| f.source.kind == kind).count();
    Ok(ImportPlanDto {
        dest: dest.to_string_lossy().into_owned(),
        to_copy: to_copy.len(),
        already: plan.files.len() - to_copy.len(),
        bytes: to_copy.iter().map(|f| f.source.size).sum(),
        raws: count(Kind::Raw),
        images: count(Kind::Image),
        videos: count(Kind::Video),
        folders: plan
            .folders()
            .iter()
            .map(|f| f.to_string_lossy().into_owned())
            .collect(),
        source,
    })
}

/// Bilan d'un import.
#[derive(Debug, Serialize)]
pub struct ImportReportDto {
    copied: usize,
    bytes: u64,
    already: usize,
    errors: Vec<(String, String)>,
    folders: Vec<String>,
}

#[derive(Clone, Serialize)]
struct ImportProgress {
    done: usize,
    total: usize,
}

/// Copie et vérifie les fichiers de la carte. La carte n'est jamais modifiée.
#[tauri::command(async)]
pub fn photo_import_run(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
    source: String,
    session: String,
    utc_offset_minutes: i64,
) -> Result<ImportReportDto, String> {
    let (plan, _) = with_key(&photo, |key| {
        make_plan(&state, key, &source, &session, utc_offset_minutes)
    })?;
    let mut index = with_key(&photo, |key| Ok(read_index(&state, key)))?;
    let rules = state.rules()?;
    // La copie dure : la session n'est pas tenue pendant ce temps, et chaque fichier copié
    // compte comme une activité (pas de verrouillage automatique au milieu d'un import).
    let report = import::run(&plan, &mut index, &rules, |done, total| {
        touch(&photo);
        let _ = app.emit("photo-import", ImportProgress { done, total });
    });
    let folders: Vec<String> = plan
        .folders()
        .iter()
        .map(|f| f.to_string_lossy().into_owned())
        .collect();
    // Journal en clair (chemins seulement, THREATS P5) : ce qui a été importé, d'où, où.
    let line = serde_json::json!({
        "date": rules::iso_utc(now_unix()),
        "source": source,
        "copies": report.copied,
        "deja_importes": report.already,
        "erreurs": report.errors.len(),
        "dossiers": folders,
    });
    let _ = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(space_dir(&state).join("imports.jsonl"))
        .and_then(|mut f| {
            use std::io::Write;
            writeln!(f, "{line}")
        });
    with_key(&photo, |key| {
        remember_recent(&state, key, &folders)?;
        let bytes = serde_json::to_vec(&index).map_err(|e| e.to_string())?;
        Vault::new(&Lock::new(&space_dir(&state)).vault_dir(), key)
            .write("import-index", &bytes)
            .map_err(|e| e.to_string())
    })
    .map_err(|e| format!("Import fait, mais l'index n'a pas pu être enregistré : {e}"))?;
    Ok(ImportReportDto {
        copied: report.copied,
        bytes: report.bytes,
        already: report.already,
        errors: report
            .errors
            .iter()
            .map(|(p, e)| (p.to_string_lossy().into_owned(), e.clone()))
            .collect(),
        folders,
    })
}

/// Dossier de destination des imports (enregistré chiffré dans le coffre).
#[tauri::command(async)]
pub fn photo_import_dest(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
) -> Result<String, String> {
    with_key(&photo, |key| {
        Ok(import_dest(&state, &read_settings(&state, key))
            .to_string_lossy()
            .into_owned())
    })
}

/// Change le dossier de destination des imports (absolu, hors zones interdites).
#[tauri::command(async)]
pub fn photo_set_import_dest(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
    dest: String,
) -> Result<String, String> {
    let path = std::path::PathBuf::from(&dest);
    if !path.is_absolute() || !path.is_dir() {
        return Err("Dossier introuvable.".into());
    }
    if let Some(reason) = state.rules()?.check(&dest) {
        return Err(format!("Dossier interdit : {reason}"));
    }
    with_key(&photo, |key| {
        let mut settings = read_settings(&state, key);
        settings.import_dest = Some(dest.clone());
        write_settings(&state, key, &settings)
    })?;
    Ok(dest)
}

// --- Séances récentes (liste des sauvegardes à vérifier) ------------------------------

const MAX_RECENT: usize = 12;

fn remember_recent(state: &AppState, key: &DataKey, folders: &[String]) -> Result<(), String> {
    let mut settings = read_settings(state, key);
    for folder in folders.iter().rev() {
        settings.recent.retain(|f| f != folder);
        settings.recent.insert(0, folder.clone());
    }
    settings.recent.truncate(MAX_RECENT);
    write_settings(state, key, &settings)
}

fn allowed_folder(state: &AppState, folder: &str) -> Result<std::path::PathBuf, String> {
    let path = std::path::PathBuf::from(folder);
    if !path.is_absolute() || !path.is_dir() {
        return Err("Dossier introuvable.".into());
    }
    if let Some(reason) = state.rules()?.check(folder) {
        return Err(format!("Dossier interdit : {reason}"));
    }
    Ok(path)
}

/// Séances ouvertes ou importées récemment.
#[tauri::command(async)]
pub fn photo_recent(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
) -> Result<Vec<String>, String> {
    with_key(&photo, |key| {
        Ok(read_settings(&state, key)
            .recent
            .into_iter()
            .filter(|f| std::path::Path::new(f).is_dir())
            .collect())
    })
}

// --- P15 : vérification des sauvegardes -----------------------------------------------------

/// Emplacements de sauvegarde déclarés (chiffrés dans le coffre).
#[tauri::command(async)]
pub fn photo_backups(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
) -> Result<Vec<String>, String> {
    with_key(&photo, |key| Ok(read_settings(&state, key).backups))
}

/// Ajoute ou retire un emplacement de sauvegarde (dossier existant, hors zones interdites).
#[tauri::command(async)]
pub fn photo_set_backup(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
    path: String,
    present: bool,
) -> Result<Vec<String>, String> {
    if present {
        allowed_folder(&state, &path)?;
    }
    with_key(&photo, |key| {
        let mut settings = read_settings(&state, key);
        settings.backups.retain(|b| *b != path);
        if present {
            settings.backups.push(path.clone());
        }
        write_settings(&state, key, &settings)?;
        Ok(settings.backups)
    })
}

/// Bilan des sauvegardes d'une séance.
#[derive(Debug, Serialize)]
pub struct BackupDto {
    total: usize,
    backed_up: usize,
    only_here: Vec<String>,
    unverifiable: usize,
    complete: bool,
    single_copy: bool,
    backups: usize,
}

/// Vérifie qu'une séance existe ailleurs : chaque original est cherché, identique (taille puis
/// BLAKE3), dans les sauvegardes déclarées. Tout est seulement lu ; 2 minutes au plus.
#[tauri::command(async)]
pub fn photo_backup_check(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
    folder: String,
) -> Result<BackupDto, String> {
    let root = allowed_folder(&state, &folder)?;
    let backups: Vec<std::path::PathBuf> = with_key(&photo, |key| {
        Ok(read_settings(&state, key)
            .backups
            .into_iter()
            .map(std::path::PathBuf::from)
            .filter(|b| b.is_dir() && !b.starts_with(&root) && !root.starts_with(b))
            .collect())
    })?;
    let files: Vec<(std::path::PathBuf, u64)> = import::list_media(&root)
        .into_iter()
        .map(|f| (f.path, f.size))
        .collect();
    let deadline = Instant::now() + Duration::from_secs(120);
    let report = organizer_core::photo::backup::check(
        &files,
        &backups,
        &state.rules()?,
        &organizer_os::NativeCloud,
        deadline,
    );
    touch(&photo);
    Ok(BackupDto {
        single_copy: report.single_copy(),
        total: report.total,
        backed_up: report.backed_up,
        only_here: report
            .only_here
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect(),
        unverifiable: report.unverifiable,
        complete: report.complete,
        backups: backups.len(),
    })
}

/// Réinitialise l'espace (mot de passe oublié) : coffre détruit, **aucune photo touchée**.
/// Les règles acceptées restent acceptées.
#[tauri::command(async)]
pub fn photo_reset(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
) -> Result<PhotoStatus, String> {
    *guard(&photo) = None;
    reset_space(&state)?;
    Ok(status(&state, &photo))
}

/// Détruit le coffre de l'espace (aussi appelé par « Effacer mes données »).
pub fn reset_space(state: &AppState) -> Result<(), String> {
    Lock::new(&space_dir(state))
        .reset()
        .map_err(|e: LockError| e.to_string())
}

/// Verrouille l'espace (fermeture de l'app, « Effacer mes données »).
pub fn lock_now(app: &AppHandle) {
    if let Some(photo) = app.try_state::<PhotoState>() {
        *guard(&photo) = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: Duration = Duration::from_secs(60);

    #[test]
    fn the_space_locks_after_the_chosen_idle_time() {
        let tick = Duration::from_secs(5);
        assert_eq!(lock_reason(9 * MIN, 10 * MIN, tick, tick), None);
        assert!(
            lock_reason(10 * MIN, 10 * MIN, tick, tick).is_some_and(|r| r.contains("inactivité"))
        );
    }

    #[test]
    fn a_sleep_is_seen_as_a_wall_clock_jump_and_locks() {
        // 2 h de veille : l'horloge murale avance, la monotone presque pas.
        let reason = lock_reason(Duration::ZERO, 10 * MIN, 120 * MIN, Duration::from_secs(5));
        assert!(reason.is_some_and(|r| r.contains("veille")));
        // Un simple retard de la surveillance (quelques secondes) ne compte pas.
        let lag = lock_reason(
            Duration::ZERO,
            10 * MIN,
            Duration::from_secs(12),
            Duration::from_secs(5),
        );
        assert_eq!(lag, None);
    }
}
