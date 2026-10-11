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

fn open_session(app: &AppHandle, state: &AppState, photo: &PhotoState, key: DataKey) {
    let vault = Vault::new(&Lock::new(&space_dir(state)).vault_dir(), &key);
    let minutes = vault
        .read("reglages")
        .and_then(|bytes| serde_json::from_slice::<Settings>(&bytes).ok())
        .map(|s| s.auto_lock_minutes)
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
    if let Some(session) = guard(&photo).as_mut() {
        session.last_activity = Instant::now();
    }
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
        let settings = serde_json::to_vec(&Settings {
            auto_lock_minutes: minutes,
        })
        .map_err(|e| e.to_string())?;
        Vault::new(&Lock::new(&space_dir(&state)).vault_dir(), &session.key)
            .write("reglages", &settings)
            .map_err(|e| e.to_string())?;
        session.auto_lock = Duration::from_secs(u64::from(minutes) * 60);
        session.last_activity = Instant::now();
    }
    Ok(status(&state, &photo))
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
