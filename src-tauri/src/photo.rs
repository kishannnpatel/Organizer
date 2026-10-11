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

use organizer_core::exec::{self, SidecarWrite};
use organizer_core::photo::cull::{self, Action, Choice, Mark, Marks};
use organizer_core::photo::export;
use organizer_core::photo::import::{self, ImportIndex, Kind};
use organizer_core::photo::lock::{DataKey, KdfParams, Lock, LockError, MIN_PASSWORD_CHARS};
use organizer_core::photo::quality::{self, Analysis, FaceBox};
use organizer_core::photo::rules::{self, Acceptance};
use organizer_core::photo::vault::Vault;
use organizer_core::photo::xmp;
use organizer_os::NativeTrash;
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
    /// Seuil de netteté sous lequel une photo est « possiblement floue ».
    #[serde(default = "default_blur_threshold")]
    blur_threshold: f64,
    /// Emplacements de sauvegarde déclarés (P15).
    #[serde(default)]
    backups: Vec<String>,
}

fn default_blur_threshold() -> f64 {
    quality::DEFAULT_BLUR_THRESHOLD
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            auto_lock_minutes: DEFAULT_AUTO_LOCK,
            import_dest: None,
            recent: Vec::new(),
            blur_threshold: quality::DEFAULT_BLUR_THRESHOLD,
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

// --- P4 : lecture rapide ---------------------------------------------------------------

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

/// Une photo de la séance (un fichier, ou une paire RAW + JPEG traitée comme un tout).
#[derive(Debug, Serialize)]
pub struct MediaItem {
    /// Fichier qui fournit l'aperçu (le RAW s'il y en a un).
    path: String,
    name: String,
    kind: Kind,
    size: u64,
    modified: u64,
    /// Tous les fichiers de la photo, marqués ensemble.
    members: Vec<String>,
    mark: Mark,
}

/// Le contenu d'une séance.
#[derive(Debug, Serialize)]
pub struct Library {
    folder: String,
    items: Vec<MediaItem>,
    /// Séances détectées (plus de 2 h sans photo = nouvelle séance) : chemins des photos.
    sessions: Vec<Vec<String>>,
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

/// Photos et vidéos d'un dossier de séance (sous-dossiers compris, fichiers cachés exclus).
#[tauri::command(async)]
pub fn photo_library(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
    folder: String,
) -> Result<Library, String> {
    let path = allowed_folder(&state, &folder)?;
    let marks = with_key(&photo, |key| {
        remember_recent(&state, key, std::slice::from_ref(&folder))?;
        Ok(read_marks(&state, key, &folder))
    })?;
    let items: Vec<MediaItem> = cull::shots(import::list_media(&path))
        .into_iter()
        .map(|shot| MediaItem {
            name: shot
                .main
                .path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            mark: known_mark(&marks, &shot.main.path),
            path: shot.main.path.to_string_lossy().into_owned(),
            kind: shot.main.kind,
            size: shot.main.size,
            modified: shot.main.modified,
            members: shot
                .members
                .iter()
                .map(|m| m.to_string_lossy().into_owned())
                .collect(),
        })
        .collect();
    let times: Vec<u64> = items.iter().map(|i: &MediaItem| i.modified).collect();
    let sessions = cull::sessions(&times, cull::DEFAULT_SESSION_GAP_SECS)
        .into_iter()
        .map(|group| group.iter().map(|&i| items[i].path.clone()).collect())
        .collect();
    Ok(Library {
        folder,
        items,
        sessions,
    })
}

/// La marque d'une photo : celle du coffre, sinon celle de son XMP (tri fait ailleurs, dans
/// Lightroom ou Bridge : les notes sont reprises).
fn known_mark(marks: &Marks, photo: &std::path::Path) -> Mark {
    let mark = marks.get(photo);
    if mark != Mark::default() {
        return mark;
    }
    std::fs::read_to_string(xmp::sidecar(photo))
        .map(|x| xmp::mark_of(&xmp::read(&x)))
        .unwrap_or_default()
}

fn marks_name(vault: &Vault<'_>, folder: &str) -> String {
    vault.name_for("tri", folder)
}

fn read_marks(state: &AppState, key: &DataKey, folder: &str) -> Marks {
    let vault = Vault::new(&Lock::new(&space_dir(state)).vault_dir(), key);
    vault
        .read(&marks_name(&vault, folder))
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Applique une touche de tri (`P`, `X`, `U`, `0`-`5`, `6`-`9`) à une photo, c'est-à-dire à
/// tous ses fichiers (paire RAW + JPEG). Rien ne bouge sur le disque : seule la marque change.
#[tauri::command(async)]
pub fn photo_mark(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
    folder: String,
    members: Vec<String>,
    key: String,
) -> Result<Mark, String> {
    let action = Action::from_key(&key).ok_or("Touche de tri inconnue.")?;
    let root = allowed_folder(&state, &folder)?;
    let members: Vec<std::path::PathBuf> = members.iter().map(std::path::PathBuf::from).collect();
    if members.is_empty() || members.iter().any(|m| !m.starts_with(&root)) {
        return Err("Photo hors de la séance.".into());
    }
    touch(&photo);
    with_key(&photo, |data_key| {
        let mut marks = read_marks(&state, data_key, &folder);
        // Une photo triée ailleurs (XMP) garde ses notes quand on la retouche ici.
        if let Some(first) = members.first()
            && marks.get(first) == Mark::default()
        {
            marks.set(&members, known_mark(&marks, first));
        }
        let mark = marks.apply(&members, action);
        let vault = Vault::new(&Lock::new(&space_dir(&state)).vault_dir(), data_key);
        let bytes = serde_json::to_vec(&marks).map_err(|e| e.to_string())?;
        vault
            .write(&marks_name(&vault, &folder), &bytes)
            .map_err(|e| e.to_string())?;
        Ok(mark)
    })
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

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base64 standard (RFC 4648), pour afficher une miniature en `data:` sans fichier en clair.
pub fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(BASE64[(n >> (18 - 6 * i) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn media_id(path: &std::path::Path) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|_| "Fichier introuvable.".to_owned())?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    Ok(format!(
        "{}|{}|{modified}",
        path.to_string_lossy(),
        meta.len()
    ))
}

fn media_path(state: &AppState, path: &str) -> Result<std::path::PathBuf, String> {
    let path = std::path::PathBuf::from(path);
    if !path.is_absolute() || !path.is_file() || import::kind_of(&path).is_none() {
        return Err("Photo introuvable.".into());
    }
    if let Some(reason) = state.rules()?.check(&path.to_string_lossy()) {
        return Err(format!("Fichier interdit : {reason}"));
    }
    Ok(path)
}

/// Taille des aperçus : miniature de la grille, ou grande image de la loupe.
fn preview_size(size: &str) -> Result<(u32, &'static str), String> {
    match size {
        "mini" => Ok((480, "mini")),
        "grand" => Ok((2048, "grand")),
        _ => Err("Taille d'aperçu inconnue.".into()),
    }
}

/// Aperçu d'une photo (`data:image/jpeg;base64,…`) : l'aperçu intégré au RAW, lu par le
/// système, mis en cache **chiffré** dans le coffre. Jamais écrit en clair sur le disque.
#[tauri::command(async)]
pub fn photo_preview(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
    path: String,
    size: String,
) -> Result<String, String> {
    let path = media_path(&state, &path)?;
    let (max_px, prefix) = preview_size(&size)?;
    let id = media_id(&path)?;
    let cached = with_key(&photo, |key| {
        let vault = Vault::new(&Lock::new(&space_dir(&state)).vault_dir(), key);
        Ok(vault.read(&vault.name_for(prefix, &id)))
    })?;
    let jpeg = match cached {
        Some(jpeg) => jpeg,
        None => {
            let jpeg = if import::kind_of(&path) == Some(Kind::Video) {
                // Une vidéo : une image de son début, extraite par le système.
                organizer_media::video_frames(&path, 1, f64::from(max_px))?
                    .into_iter()
                    .next()
                    .ok_or("image de la vidéo introuvable")?
            } else {
                organizer_media::preview_jpeg(&path, max_px, 0.82)?
            };
            with_key(&photo, |key| {
                let vault = Vault::new(&Lock::new(&space_dir(&state)).vault_dir(), key);
                vault
                    .write(&vault.name_for(prefix, &id), &jpeg)
                    .map_err(|e| e.to_string())
            })?;
            jpeg
        }
    };
    touch(&photo);
    Ok(format!("data:image/jpeg;base64,{}", base64(&jpeg)))
}

/// Quatre images réparties dans une vidéo, pour l'aperçu au survol (cache chiffré).
#[tauri::command(async)]
pub fn photo_video_frames(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
    path: String,
) -> Result<Vec<String>, String> {
    let path = media_path(&state, &path)?;
    if import::kind_of(&path) != Some(Kind::Video) {
        return Err("Pas une vidéo.".into());
    }
    let id = media_id(&path)?;
    let cached = with_key(&photo, |key| {
        let vault = Vault::new(&Lock::new(&space_dir(&state)).vault_dir(), key);
        Ok(vault.read(&vault.name_for("survol", &id)))
    })?;
    let frames: Vec<Vec<u8>> = match cached.and_then(|b| serde_json::from_slice(&b).ok()) {
        Some(frames) => frames,
        None => {
            let frames = organizer_media::video_frames(&path, 4, 360.0)?;
            with_key(&photo, |key| {
                let vault = Vault::new(&Lock::new(&space_dir(&state)).vault_dir(), key);
                let bytes = serde_json::to_vec(&frames).map_err(|e| e.to_string())?;
                vault
                    .write(&vault.name_for("survol", &id), &bytes)
                    .map_err(|e| e.to_string())
            })?;
            frames
        }
    };
    touch(&photo);
    Ok(frames
        .iter()
        .map(|f| format!("data:image/jpeg;base64,{}", base64(f)))
        .collect())
}

/// Ce que l'appareil a noté à la prise de vue.
#[derive(Debug, Serialize)]
pub struct InfoDto {
    width: Option<u32>,
    height: Option<u32>,
    taken: Option<String>,
    camera: Option<String>,
    lens: Option<String>,
    iso: Option<f64>,
    exposure: Option<String>,
    f_number: Option<f64>,
    focal_mm: Option<f64>,
}

/// Vitesse d'obturation lisible : « 1/250 s », « 2 s ».
pub fn shutter(seconds: f64) -> String {
    if seconds >= 1.0 || seconds <= 0.0 {
        format!("{} s", (seconds * 10.0).round() / 10.0)
    } else {
        format!("1/{} s", (1.0 / seconds).round())
    }
}

/// Métadonnées de prise de vue d'une photo.
#[tauri::command(async)]
pub fn photo_info(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
    path: String,
) -> Result<InfoDto, String> {
    let path = media_path(&state, &path)?;
    with_key(&photo, |_| Ok(()))?;
    let info = organizer_media::photo_info(&path)?;
    let camera = match (info.make, info.model) {
        (Some(make), Some(model)) if model.starts_with(&make) => Some(model),
        (Some(make), Some(model)) => Some(format!("{make} {model}")),
        (make, model) => make.or(model),
    };
    Ok(InfoDto {
        width: info.width,
        height: info.height,
        taken: info.taken,
        camera,
        lens: info.lens,
        iso: info.iso,
        exposure: info.exposure_secs.map(shutter),
        f_number: info.f_number.map(|f| (f * 10.0).round() / 10.0),
        focal_mm: info.focal_mm.map(f64::round),
    })
}

// --- P7 et suivants : analyse d'une séance (suggestions, jamais de rejet automatique) ----

/// Ce qu'une vidéo dit d'elle-même (P12).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VideoMeta {
    duration_secs: Option<f64>,
    width: Option<u32>,
    height: Option<u32>,
    fps: Option<f64>,
    codec: Option<String>,
}

/// Résultats d'analyse d'une séance, par chemin (chiffrés dans le coffre).
#[derive(Debug, Default, Serialize, Deserialize)]
struct Analyses {
    /// chemin → (identité « chemin|taille|date », analyse) : une photo modifiée est réanalysée.
    items: std::collections::BTreeMap<String, (String, Analysis)>,
    /// Vidéos : chemin → (identité, métadonnées).
    #[serde(default)]
    videos: std::collections::BTreeMap<String, (String, VideoMeta)>,
    /// Groupes de vidéos identiques (octet pour octet).
    #[serde(default)]
    video_duplicates: Vec<Vec<String>>,
}

fn analyses_name(vault: &Vault<'_>, folder: &str) -> String {
    vault.name_for("analyse", folder)
}

fn read_analyses(state: &AppState, key: &DataKey, folder: &str) -> Analyses {
    let vault = Vault::new(&Lock::new(&space_dir(state)).vault_dir(), key);
    vault
        .read(&analyses_name(&vault, folder))
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Analyse d'une photo, pour l'interface.
#[derive(Debug, Clone, Serialize)]
pub struct AnalysisDto {
    path: String,
    analysis: Analysis,
}

/// Résultat de l'analyse d'une séance : par photo, plus les rafales et les seuils.
#[derive(Debug, Serialize)]
pub struct SessionAnalysis {
    blur_threshold: f64,
    /// Part de pixels cramés (≥ 250) au-delà de laquelle une photo est signalée.
    highlight_limit: f64,
    /// Part de pixels bouchés (≤ 5) au-delà de laquelle une photo est signalée.
    shadow_limit: f64,
    items: Vec<AnalysisDto>,
    /// Rafales (P8), avec la meilleure suggérée.
    bursts: Vec<quality::Burst>,
    /// Vidéos (P12) : métadonnées par chemin.
    videos: std::collections::BTreeMap<String, VideoMeta>,
    /// Sous cette durée (secondes), un clip est suggéré comme accidentel.
    short_clip_secs: f64,
    video_duplicates: Vec<Vec<String>>,
}

fn session_analysis(state: &AppState, key: &DataKey, folder: &str) -> SessionAnalysis {
    let stored = read_analyses(state, key, folder);
    let videos = stored
        .videos
        .into_iter()
        .map(|(path, (_, meta))| (path, meta))
        .collect();
    let video_duplicates = stored.video_duplicates;
    let items: Vec<AnalysisDto> = stored
        .items
        .into_iter()
        .map(|(path, (_, analysis))| AnalysisDto { path, analysis })
        .collect();
    let bursts = quality::bursts(
        items
            .iter()
            .map(|i| quality::BurstCandidate {
                id: i.path.clone(),
                taken: i.analysis.taken,
                dhash: i.analysis.dhash,
                sharpness: i.analysis.sharpness.score,
                eyes_closed: i.analysis.eyes_closed,
            })
            .collect(),
    );
    SessionAnalysis {
        blur_threshold: read_settings(state, key).blur_threshold,
        highlight_limit: quality::DEFAULT_HIGHLIGHT_LIMIT,
        shadow_limit: quality::DEFAULT_SHADOW_LIMIT,
        items,
        bursts,
        videos,
        short_clip_secs: quality::DEFAULT_SHORT_CLIP_SECS,
        video_duplicates,
    }
}

/// Analyses déjà faites pour une séance (sans rien recalculer).
#[tauri::command(async)]
pub fn photo_analysis(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
    folder: String,
) -> Result<SessionAnalysis, String> {
    allowed_folder(&state, &folder)?;
    with_key(&photo, |key| Ok(session_analysis(&state, key, &folder)))
}

/// Analyse une photo : aperçu 1024 px (système), visages (Vision, sur cet ordinateur),
/// puis netteté. Rien n'est envoyé nulle part, rien n'est déplacé ni marqué.
fn analyze_one(path: &std::path::Path) -> Result<Analysis, String> {
    let jpeg = organizer_media::preview_jpeg(path, 1024, 0.92)?;
    let faces: Vec<FaceBox> = organizer_media::faces(&jpeg)
        .unwrap_or_default()
        .into_iter()
        .map(|f| FaceBox {
            x: f.x,
            y: f.y,
            w: f.w,
            h: f.h,
            left_eye: f.left_eye,
            right_eye: f.right_eye,
        })
        .collect();
    let taken = organizer_media::photo_info(path)
        .ok()
        .and_then(|info| quality::exif_seconds(info.taken.as_deref()?, info.subsec.as_deref()));
    quality::analyze(&jpeg, &faces, taken)
}

/// Analyse toutes les photos d'une séance (celles déjà analysées et inchangées sont gardées).
/// Ce ne sont que des suggestions : **aucune photo n'est rejetée ni déplacée** (règle 3).
#[tauri::command(async)]
pub fn photo_analyze(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
    folder: String,
) -> Result<SessionAnalysis, String> {
    let root = allowed_folder(&state, &folder)?;
    let mut analyses = with_key(&photo, |key| Ok(read_analyses(&state, key, &folder)))?;
    let all = cull::shots(import::list_media(&root));
    let (videos, shots): (Vec<_>, Vec<_>) =
        all.into_iter().partition(|s| s.main.kind == Kind::Video);
    let total = shots.len() + videos.len();
    for (done, video) in videos.iter().enumerate() {
        let path = video.main.path.to_string_lossy().into_owned();
        let id = media_id(&video.main.path)?;
        let fresh = analyses
            .videos
            .get(&path)
            .is_some_and(|(known, _)| *known == id);
        if !fresh && let Ok(info) = organizer_media::video_info(&video.main.path) {
            let meta = VideoMeta {
                duration_secs: info.duration_secs,
                width: info.width,
                height: info.height,
                fps: info.fps,
                codec: info.codec,
            };
            analyses.videos.insert(path, (id, meta));
        }
        touch(&photo);
        let _ = app.emit(
            "photo-analyse",
            ImportProgress {
                done: done + 1,
                total,
            },
        );
    }
    analyses.video_duplicates = quality::identical_groups(
        &videos
            .iter()
            .map(|v| (v.main.path.clone(), v.main.size))
            .collect::<Vec<_>>(),
    )
    .into_iter()
    .map(|g| g.iter().map(|p| p.to_string_lossy().into_owned()).collect())
    .collect();
    let offset = videos.len();
    for (done, shot) in shots.iter().enumerate() {
        let path = shot.main.path.to_string_lossy().into_owned();
        let id = media_id(&shot.main.path)?;
        let fresh = analyses
            .items
            .get(&path)
            .is_some_and(|(known, _)| *known == id);
        if !fresh && let Ok(analysis) = analyze_one(&shot.main.path) {
            analyses.items.insert(path, (id, analysis));
        }
        touch(&photo);
        let _ = app.emit(
            "photo-analyse",
            ImportProgress {
                done: offset + done + 1,
                total,
            },
        );
    }
    let present: std::collections::BTreeSet<String> = shots
        .iter()
        .chain(&videos)
        .map(|s| s.main.path.to_string_lossy().into_owned())
        .collect();
    analyses.items.retain(|path, _| present.contains(path));
    analyses.videos.retain(|path, _| present.contains(path));
    with_key(&photo, |key| {
        let vault = Vault::new(&Lock::new(&space_dir(&state)).vault_dir(), key);
        let bytes = serde_json::to_vec(&analyses).map_err(|e| e.to_string())?;
        vault
            .write(&analyses_name(&vault, &folder), &bytes)
            .map_err(|e| e.to_string())?;
        Ok(session_analysis(&state, key, &folder))
    })
}

/// Règle le seuil sous lequel une photo est « possiblement floue » (enregistré chiffré).
#[tauri::command(async)]
pub fn photo_set_blur_threshold(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
    threshold: f64,
) -> Result<f64, String> {
    if !(1.0..=500.0).contains(&threshold) {
        return Err("Seuil de netteté hors des valeurs permises.".into());
    }
    with_key(&photo, |key| {
        let mut settings = read_settings(&state, key);
        settings.blur_threshold = threshold;
        write_settings(&state, key, &settings)?;
        Ok(threshold)
    })
}

// --- P11 : notes dans des fichiers XMP (aperçu, journal, annulation) --------------------

fn xmp_journal(state: &AppState) -> std::path::PathBuf {
    space_dir(state).join("xmp-journal.jsonl")
}

/// Écritures XMP à faire pour une séance : une par photo dont la marque diffère de ce que dit
/// son XMP (créé s'il n'existe pas). Pour une paire RAW + JPEG, l'XMP du RAW.
fn xmp_writes(state: &AppState, key: &DataKey, folder: &str) -> Result<Vec<SidecarWrite>, String> {
    let root = allowed_folder(state, folder)?;
    let marks = read_marks(state, key, folder);
    let mut writes = Vec::new();
    for shot in cull::shots(import::list_media(&root)) {
        if shot.main.kind == Kind::Video {
            continue;
        }
        let mark = marks.get(&shot.main.path);
        let path = xmp::sidecar(&shot.main.path);
        let previous = std::fs::read_to_string(&path).ok();
        let current = previous
            .as_deref()
            .map(|x| xmp::mark_of(&xmp::read(x)))
            .unwrap_or_default();
        // Le « garder » n'a pas d'équivalent XMP portable : il reste dans le coffre.
        let as_xmp = Mark {
            choice: if mark.choice == Choice::Keep {
                Choice::Undecided
            } else {
                mark.choice
            },
            ..mark
        };
        let same = as_xmp == current;
        if same || (previous.is_none() && as_xmp == Mark::default()) {
            continue;
        }
        writes.push(SidecarWrite {
            content: xmp::render(previous.as_deref(), mark),
            path,
            previous,
        });
    }
    Ok(writes)
}

/// Aperçu d'une écriture XMP.
#[derive(Debug, Serialize)]
pub struct XmpPlan {
    creates: usize,
    updates: usize,
    files: Vec<String>,
}

/// Ce que l'écriture des XMP ferait (rien n'est écrit).
#[tauri::command(async)]
pub fn photo_xmp_plan(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
    folder: String,
) -> Result<XmpPlan, String> {
    let writes = with_key(&photo, |key| xmp_writes(&state, key, &folder))?;
    Ok(XmpPlan {
        creates: writes.iter().filter(|w| w.previous.is_none()).count(),
        updates: writes.iter().filter(|w| w.previous.is_some()).count(),
        files: writes
            .iter()
            .map(|w| w.path.to_string_lossy().into_owned())
            .collect(),
    })
}

/// Bilan d'une écriture XMP.
#[derive(Debug, Serialize)]
pub struct XmpReport {
    created: usize,
    updated: usize,
    skipped: usize,
}

/// Écrit les XMP de la séance (après l'aperçu). Les photos ne sont jamais modifiées ; l'ancien
/// contenu de chaque XMP est noté au journal avant d'écrire.
#[tauri::command(async)]
pub fn photo_xmp_write(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
    folder: String,
) -> Result<XmpReport, String> {
    let writes = with_key(&photo, |key| xmp_writes(&state, key, &folder))?;
    let rules = state.rules()?;
    let report = exec::write_sidecars(&writes, &xmp_journal(&state), &rules)?;
    touch(&photo);
    Ok(XmpReport {
        created: report.created,
        updated: report.updated,
        skipped: report.skipped.len(),
    })
}

/// Annule la dernière écriture XMP : anciens contenus rétablis, fichiers créés à la corbeille.
#[tauri::command(async)]
pub fn photo_xmp_undo(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
) -> Result<usize, String> {
    with_key(&photo, |_| Ok(()))?;
    exec::undo_sidecars(&xmp_journal(&state), &NativeTrash)
}

// --- P13 : séances, lot de suggestions, rangement des rejetées --------------------------

/// Une photo suggérée au rejet, et pourquoi.
#[derive(Debug, Serialize)]
pub struct SuggestedReject {
    members: Vec<String>,
    reasons: Vec<String>,
}

fn suggested_rejects(
    state: &AppState,
    key: &DataKey,
    folder: &str,
) -> Result<Vec<SuggestedReject>, String> {
    let root = allowed_folder(state, folder)?;
    let analyses = read_analyses(state, key, folder);
    let threshold = read_settings(state, key).blur_threshold;
    let mut out = Vec::new();
    for shot in cull::shots(import::list_media(&root)) {
        let path = shot.main.path.to_string_lossy().into_owned();
        let mut reasons = Vec::new();
        if let Some((_, a)) = analyses.items.get(&path) {
            if a.sharpness.score < threshold {
                reasons.push(format!(
                    "possiblement floue (score {:.0}, seuil {threshold:.0})",
                    a.sharpness.score
                ));
            }
            if a.eyes_closed {
                reasons.push("yeux fermés ?".to_owned());
            }
        }
        if let Some((_, v)) = analyses.videos.get(&path)
            && quality::short_clip(v.duration_secs, quality::DEFAULT_SHORT_CLIP_SECS)
        {
            reasons.push("clip très court".to_owned());
        }
        if !reasons.is_empty() {
            out.push(SuggestedReject {
                members: shot
                    .members
                    .iter()
                    .map(|m| m.to_string_lossy().into_owned())
                    .collect(),
                reasons,
            });
        }
    }
    Ok(out)
}

/// Rejets suggérés pour une séance (aperçu : rien ne change).
#[tauri::command(async)]
pub fn photo_suggested_rejects(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
    folder: String,
) -> Result<Vec<SuggestedReject>, String> {
    with_key(&photo, |key| suggested_rejects(&state, key, &folder))
}

fn save_marks(
    state: &AppState,
    key: &DataKey,
    folder: &str,
    name: &str,
    marks: &Marks,
) -> Result<(), String> {
    let vault = Vault::new(&Lock::new(&space_dir(state)).vault_dir(), key);
    let bytes = serde_json::to_vec(marks).map_err(|e| e.to_string())?;
    vault
        .write(&vault.name_for(name, folder), &bytes)
        .map_err(|e| e.to_string())
}

/// Accepte les rejets suggérés en un seul lot (après l'aperçu) : seules les photos encore « à
/// trier » deviennent rejetées. L'état d'avant est gardé pour annuler le lot.
#[tauri::command(async)]
pub fn photo_accept_suggestions(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
    folder: String,
) -> Result<usize, String> {
    with_key(&photo, |key| {
        let suggested: Vec<Vec<std::path::PathBuf>> = suggested_rejects(&state, key, &folder)?
            .into_iter()
            .map(|s| s.members.iter().map(std::path::PathBuf::from).collect())
            .collect();
        let mut marks = read_marks(&state, key, &folder);
        let (before, changed) = cull::accept_rejects(&mut marks, &suggested);
        save_marks(&state, key, &folder, "tri-avant-lot", &before)?;
        let vault = Vault::new(&Lock::new(&space_dir(&state)).vault_dir(), key);
        let bytes = serde_json::to_vec(&marks).map_err(|e| e.to_string())?;
        vault
            .write(&marks_name(&vault, &folder), &bytes)
            .map_err(|e| e.to_string())?;
        Ok(changed)
    })
}

/// Annule le dernier lot de suggestions acceptées : les marques reviennent comme avant.
#[tauri::command(async)]
pub fn photo_undo_suggestions(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
    folder: String,
) -> Result<(), String> {
    with_key(&photo, |key| {
        let vault = Vault::new(&Lock::new(&space_dir(&state)).vault_dir(), key);
        let before = vault
            .read(&vault.name_for("tri-avant-lot", &folder))
            .ok_or("Aucun lot de suggestions à annuler.")?;
        vault
            .write(&marks_name(&vault, &folder), &before)
            .map_err(|e| e.to_string())?;
        // Un lot ne s'annule qu'une fois.
        vault
            .write(&vault.name_for("tri-avant-lot", &folder), b"")
            .map_err(|e| e.to_string())
    })
}

/// Un déplacement proposé pour ranger une photo rejetée (chemins relatifs à la séance).
#[derive(Debug, Serialize)]
pub struct RejectMove {
    path: String,
    to: String,
}

/// Déplacements pour ranger les photos rejetées dans `Rejetées/` (avec leur JPEG et leur
/// XMP) : l'aperçu ; l'action passe ensuite par l'exécuteur (journal, annulation).
#[tauri::command(async)]
pub fn photo_reject_moves(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
    folder: String,
) -> Result<Vec<RejectMove>, String> {
    let root = allowed_folder(&state, &folder)?;
    let marks = with_key(&photo, |key| Ok(read_marks(&state, key, &folder)))?;
    let mut moves = Vec::new();
    for shot in cull::shots(import::list_media(&root)) {
        if known_mark(&marks, &shot.main.path).choice != Choice::Reject {
            continue;
        }
        let mut files = shot.members.clone();
        files.extend(
            shot.members
                .iter()
                .map(|m| xmp::sidecar(m))
                .filter(|s| s.is_file()),
        );
        for file in files {
            let Ok(relative) = file.strip_prefix(&root) else {
                continue;
            };
            if relative.starts_with("Rejetées") {
                continue;
            }
            moves.push(RejectMove {
                path: relative.to_string_lossy().into_owned(),
                to: std::path::Path::new("Rejetées")
                    .join(relative)
                    .to_string_lossy()
                    .into_owned(),
            });
        }
    }
    Ok(moves)
}

// --- P14 : export de la sélection ---------------------------------------------------------

fn export_files(
    state: &AppState,
    key: &DataKey,
    folder: &str,
    selection: &str,
    min_stars: u8,
) -> Result<Vec<std::path::PathBuf>, String> {
    let root = allowed_folder(state, folder)?;
    let marks = read_marks(state, key, folder);
    let selection = match selection {
        "kept" => export::Selection::Kept,
        "stars" => export::Selection::MinStars(min_stars.clamp(1, 5)),
        _ => return Err("Sélection inconnue.".into()),
    };
    let shots = cull::shots(import::list_media(&root));
    Ok(export::select(&shots, |p| known_mark(&marks, p), selection))
}

/// Aperçu d'un export.
#[derive(Debug, Serialize)]
pub struct ExportPlan {
    files: usize,
    bytes: u64,
    /// Fichiers où la position GPS ne peut pas être retirée (RAW, HEIC, vidéos).
    not_jpeg: usize,
}

/// Ce que l'export copierait (rien n'est copié).
#[tauri::command(async)]
pub fn photo_export_plan(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
    folder: String,
    selection: String,
    min_stars: u8,
) -> Result<ExportPlan, String> {
    let files = with_key(&photo, |key| {
        export_files(&state, key, &folder, &selection, min_stars)
    })?;
    let jpeg = |p: &std::path::Path| {
        p.extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .is_some_and(|e| e == "jpg" || e == "jpeg")
    };
    Ok(ExportPlan {
        bytes: files
            .iter()
            .filter_map(|f| std::fs::metadata(f).ok())
            .map(|m| m.len())
            .sum(),
        not_jpeg: files.iter().filter(|f| !jpeg(f)).count(),
        files: files.len(),
    })
}

/// Bilan d'un export.
#[derive(Debug, Serialize)]
pub struct ExportReportDto {
    copied: usize,
    gps_removed: usize,
    gps_kept: usize,
    errors: Vec<(String, String)>,
    dest: String,
}

/// Copie la sélection dans `dest` (jamais par-dessus un fichier ; copies relues ; GPS retiré
/// des copies JPEG si demandé). Les originaux ne bougent pas.
#[tauri::command(async)]
pub fn photo_export_run(
    state: tauri::State<'_, AppState>,
    photo: tauri::State<'_, PhotoState>,
    folder: String,
    selection: String,
    min_stars: u8,
    dest: String,
    strip_gps: bool,
) -> Result<ExportReportDto, String> {
    let files = with_key(&photo, |key| {
        export_files(&state, key, &folder, &selection, min_stars)
    })?;
    let target = std::path::PathBuf::from(&dest);
    if !target.is_absolute() || !target.is_dir() {
        return Err("Dossier de livraison introuvable.".into());
    }
    if target.starts_with(allowed_folder(&state, &folder)?) {
        return Err("Choisis un dossier de livraison en dehors de la séance.".into());
    }
    let report = export::run(&files, &target, strip_gps, &state.rules()?);
    touch(&photo);
    Ok(ExportReportDto {
        copied: report.copied,
        gps_removed: report.gps_removed,
        gps_kept: report.gps_kept.len(),
        errors: report
            .errors
            .iter()
            .map(|(p, e)| (p.to_string_lossy().into_owned(), e.clone()))
            .collect(),
        dest,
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

    /// Vitesse mesurée de l'analyse (aperçu, visages, netteté) sur un vrai fichier :
    /// `ORGANIZER_RAW_SAMPLE=/chemin/photo.ARW cargo test --release -- --ignored`.
    #[test]
    #[ignore = "demande un vrai fichier, désigné par ORGANIZER_RAW_SAMPLE"]
    fn measure_the_analysis_of_a_real_photo() {
        let Ok(sample) = std::env::var("ORGANIZER_RAW_SAMPLE") else {
            return;
        };
        for round in 0..3 {
            let start = Instant::now();
            let analysis = analyze_one(std::path::Path::new(&sample));
            println!(
                "essai {round} : {:?} en {:?}",
                analysis.map(|a| (a.sharpness.score.round(), a.sharpness.zone, a.faces)),
                start.elapsed()
            );
        }
    }

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(&[0xFF, 0xD8, 0xFF]), "/9j/");
    }

    #[test]
    fn shutter_speeds_read_like_on_a_camera() {
        assert_eq!(shutter(1.0 / 250.0), "1/250 s");
        assert_eq!(shutter(0.013_157_894), "1/76 s");
        assert_eq!(shutter(2.0), "2 s");
    }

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
