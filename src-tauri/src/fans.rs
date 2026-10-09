//! Ventilateurs, côté application (SPEC §3.10). L'application n'écrit jamais elle-même dans
//! le SMC : elle lit par le helper `organizer-fan read` (sans droits) et, pour le mode manuel,
//! lance `organizer-fan serve` en root après le mot de passe administrateur demandé par macOS.
//!
//! Le helper se connecte à l'application (127.0.0.1, port choisi au hasard), prouve son
//! identité avec un jeton à usage unique, puis reçoit un battement de cœur chaque seconde.
//! Retour au mode automatique : sur demande, à la fermeture de l'app, si elle plante ou se
//! fige (5 s sans battement), au-delà de 95 °C, et au démarrage du helper.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

/// Seuil de température au-delà duquel la main est rendue au constructeur.
const MAX_CELSIUS: f32 = 95.0;

/// Un ventilateur, tel que le helper le décrit.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Fan {
    pub id: u8,
    pub actual: f32,
    pub min: f32,
    pub max: f32,
    pub target: Option<f32>,
    pub manual: bool,
}

#[derive(Debug, Deserialize)]
struct HelperStatus {
    #[serde(default)]
    fans: Vec<Fan>,
    #[serde(default)]
    controllable: bool,
    #[serde(default)]
    reason: String,
    error: Option<String>,
}

/// Ce que l'interface affiche.
#[derive(Debug, Serialize)]
pub struct FansDto {
    fans: Vec<Fan>,
    controllable: bool,
    reason: String,
    /// Vrai si le helper root est connecté (mode manuel possible sans nouveau mot de passe).
    session: bool,
    /// Autres pilotes de ventilateur ouverts (Macs Fan Control…).
    conflicts: Vec<String>,
}

/// Connexion au helper root.
struct Session {
    writer: TcpStream,
    reader: BufReader<TcpStream>,
    last: Vec<Fan>,
}

impl Session {
    fn send(&mut self, command: &str) -> Result<Vec<Fan>, String> {
        writeln!(self.writer, "{command}").map_err(|e| format!("helper injoignable : {e}"))?;
        let mut line = String::new();
        self.reader
            .read_line(&mut line)
            .map_err(|e| format!("helper muet : {e}"))?;
        if line.is_empty() {
            return Err("le helper s'est arrêté".into());
        }
        let status: HelperStatus = serde_json::from_str(line.trim())
            .map_err(|e| format!("réponse du helper illisible : {e}"))?;
        if let Some(error) = status.error {
            return Err(error);
        }
        self.last = status.fans.clone();
        Ok(status.fans)
    }
}

/// État partagé entre les commandes et le battement de cœur.
#[derive(Default)]
pub struct FanState {
    session: Arc<Mutex<Option<Session>>>,
}

fn helper_path() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let name = if cfg!(windows) {
        "organizer-fan.exe"
    } else {
        "organizer-fan"
    };
    let path = exe
        .parent()
        .ok_or("dossier de l'application introuvable")?
        .join(name);
    if path.is_file() {
        Ok(path)
    } else {
        Err(format!(
            "helper des ventilateurs absent : {}",
            path.display()
        ))
    }
}

fn read_helper() -> Result<HelperStatus, String> {
    let output = std::process::Command::new(helper_path()?)
        .arg("read")
        .output()
        .map_err(|e| format!("helper des ventilateurs : {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    serde_json::from_slice(&output.stdout).map_err(|e| format!("helper des ventilateurs : {e}"))
}

fn lock(state: &FanState) -> std::sync::MutexGuard<'_, Option<Session>> {
    match state.session.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn dto(mut status: HelperStatus, session: bool) -> FansDto {
    let conflicts = organizer_os::health::other_fan_controllers();
    if !conflicts.is_empty() && status.controllable && !session {
        status.reason = format!(
            "{} pilote déjà le ventilateur : quitte-le avant de passer en manuel ici, sinon les deux se disputeraient la consigne.",
            conflicts.join(", ")
        );
    }
    FansDto {
        fans: status.fans,
        controllable: status.controllable,
        reason: status.reason,
        session,
        conflicts,
    }
}

/// État des ventilateurs.
#[tauri::command(async)]
pub fn fans_read(state: tauri::State<'_, FanState>) -> Result<FansDto, String> {
    let mut guard = lock(&state);
    if let Some(session) = guard.as_mut() {
        match session.send("ping") {
            Ok(fans) => {
                return Ok(dto(
                    HelperStatus {
                        fans,
                        controllable: true,
                        reason: "Mode manuel actif : retour automatique à la fermeture, si l'app se fige, ou au-delà de 95 °C.".into(),
                        error: None,
                    },
                    true,
                ));
            }
            Err(_) => *guard = None,
        }
    }
    drop(guard);
    Ok(dto(read_helper()?, false))
}

/// Coup d'œil sur le Mac, affiché en permanence dans le coin « Mon Mac ».
#[derive(Debug, Serialize)]
pub struct GlanceDto {
    celsius: Option<f32>,
    battery: Option<f32>,
    fans: Vec<Fan>,
    manual: bool,
}

/// Température la plus haute, batterie et ventilateurs, sans calcul lourd.
#[tauri::command(async)]
pub fn mac_glance(state: tauri::State<'_, FanState>) -> GlanceDto {
    // En mode manuel, le battement de cœur tient déjà l'état à jour : on ne relance rien.
    let (fans, manual) = match lock(&state).as_ref() {
        Some(session) => (session.last.clone(), true),
        None => (read_helper().map(|s| s.fans).unwrap_or_default(), false),
    };
    GlanceDto {
        celsius: organizer_os::health::max_temperature(),
        battery: organizer_os::health::battery_percent(),
        fans,
        manual,
    }
}

/// Jeton aléatoire de 32 octets, en hexadécimal.
#[cfg(unix)]
fn random_token() -> Result<String, String> {
    use std::io::Read;
    let mut bytes = [0u8; 32];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|e| format!("aléa indisponible : {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(not(unix))]
fn random_token() -> Result<String, String> {
    Err("pilotage des ventilateurs disponible sur macOS uniquement".into())
}

/// Écrit le jeton dans un fichier lisible par l'utilisateur seul (et par root).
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

/// Chemin entre apostrophes pour le shell (`'` → `'\''`).
fn shell_quote(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"))
}

/// Chaîne littérale AppleScript.
fn applescript_string(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Lance le helper en root (mot de passe administrateur) et attend qu'il se présente.
fn start_session(app: &AppHandle) -> Result<Session, String> {
    if !cfg!(target_os = "macos") {
        return Err(
            "Le pilotage des ventilateurs n'est disponible que sur macOS pour l'instant.".into(),
        );
    }
    let helper = helper_path()?;
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let token = random_token()?;
    let token_path = dir.join("fan-token");
    write_private(&token_path, &token)?;
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();

    let command = format!(
        "{} serve --connect 127.0.0.1:{port} --token-file {} > /dev/null 2>&1 &",
        shell_quote(&helper),
        shell_quote(&token_path)
    );
    let script = format!(
        "do shell script {} with administrator privileges with prompt {}",
        applescript_string(&command),
        applescript_string(
            "Organizer veut piloter le ventilateur. Il rendra la main au Mac dès que tu quittes l'application."
        )
    );
    let output = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", &script])
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr);
        return Err(if error.contains("-128") {
            "Mot de passe annulé : le ventilateur reste en automatique.".into()
        } else {
            format!("Le helper n'a pas pu démarrer : {}", error.trim())
        });
    }

    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(10);
    let stream = loop {
        match listener.accept() {
            Ok((stream, peer)) if peer.ip().is_loopback() => break stream,
            Ok(_) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(format!("le helper ne s'est pas présenté : {e}")),
        }
    };
    stream.set_nonblocking(false).map_err(|e| e.to_string())?;
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
    let mut hello = String::new();
    reader.read_line(&mut hello).map_err(|e| e.to_string())?;
    // Le jeton a servi : on l'efface du fichier (sans supprimer le fichier).
    let _ = write_private(&token_path, "");
    if hello.trim() != format!("hello {token}") {
        return Err("Un programme inconnu s'est présenté à la place du helper : refusé.".into());
    }
    Ok(Session {
        writer: stream,
        reader,
        last: Vec::new(),
    })
}

/// Battement de cœur : une fois par seconde tant que la session vit ; surveille la température.
fn heartbeat(app: AppHandle, shared: Arc<Mutex<Option<Session>>>) {
    std::thread::spawn(move || {
        let mut ticks = 0u32;
        loop {
            std::thread::sleep(Duration::from_secs(1));
            ticks += 1;
            let mut guard = match shared.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let Some(session) = guard.as_mut() else {
                return;
            };
            if session.send("ping").is_err() {
                *guard = None;
                let _ = app.emit(
                    "ventilateur",
                    "Le helper s'est arrêté : le Mac a repris la main.",
                );
                return;
            }
            if ticks.is_multiple_of(5)
                && let Some(celsius) = organizer_os::health::max_temperature()
                && celsius > MAX_CELSIUS
            {
                let _ = session.send("auto");
                let _ = session.send("quit");
                *guard = None;
                let _ = app.emit(
                    "ventilateur",
                    format!("{celsius:.0} °C : mode automatique rétabli par sécurité."),
                );
                return;
            }
        }
    });
}

/// Fixe la vitesse d'un ventilateur (mode manuel). Le premier appel demande le mot de passe.
#[tauri::command(async)]
pub fn fans_set(
    app: AppHandle,
    state: tauri::State<'_, FanState>,
    fan: u8,
    rpm: f32,
) -> Result<FansDto, String> {
    if !rpm.is_finite() {
        return Err("Vitesse invalide.".into());
    }
    if lock(&state).is_none() {
        let conflicts = organizer_os::health::other_fan_controllers();
        if !conflicts.is_empty() {
            return Err(format!(
                "{} pilote déjà le ventilateur : quitte-le d'abord, sinon les deux se disputeraient la consigne.",
                conflicts.join(", ")
            ));
        }
        // Le mot de passe peut prendre du temps : le verrou n'est pas tenu pendant ce temps.
        let mut session = start_session(&app)?;
        let mut guard = lock(&state);
        if guard.is_none() {
            *guard = Some(session);
            heartbeat(app.clone(), state.session.clone());
        } else {
            let _ = writeln!(session.writer, "quit");
        }
    }
    let mut guard = lock(&state);
    let Some(session) = guard.as_mut() else {
        return Err("session du helper perdue".into());
    };
    match session.send(&format!("set {fan} {rpm:.0}")) {
        Ok(fans) => Ok(dto(
            HelperStatus {
                fans,
                controllable: true,
                reason: "Mode manuel actif : retour automatique à la fermeture, si l'app se fige, ou au-delà de 95 °C.".into(),
                error: None,
            },
            true,
        )),
        Err(error) => {
            *guard = None;
            Err(error)
        }
    }
}

/// Rend la main au mode automatique du constructeur et arrête le helper.
#[tauri::command(async)]
pub fn fans_auto(state: tauri::State<'_, FanState>) -> Result<FansDto, String> {
    release(&state);
    Ok(dto(read_helper()?, false))
}

fn release(state: &FanState) {
    let mut guard = lock(state);
    if let Some(session) = guard.as_mut() {
        let _ = session.send("auto");
        let _ = writeln!(session.writer, "quit");
    }
    *guard = None;
}

/// À la fermeture de l'application : le constructeur reprend la main.
pub fn shutdown(app: &AppHandle) {
    if let Some(state) = app.try_state::<FanState>() {
        release(&state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_cannot_escape_their_quotes() {
        assert_eq!(shell_quote(Path::new("/a b/c'd")), "'/a b/c'\\''d'");
        assert_eq!(applescript_string("say \"x\" \\"), "\"say \\\"x\\\" \\\\\"");
    }

    #[test]
    fn the_helper_status_is_understood() -> Result<(), serde_json::Error> {
        let status: HelperStatus = serde_json::from_str(
            r#"{"fans":[{"id":0,"actual":2317,"min":2317,"max":6550,"target":null,"manual":false}],"controllable":true,"reason":"ok"}"#,
        )?;
        assert_eq!(status.fans[0].max, 6550.0);
        assert!(status.controllable && status.error.is_none());
        let error: HelperStatus = serde_json::from_str(r#"{"error":"clé refusée"}"#)?;
        assert_eq!(error.error.as_deref(), Some("clé refusée"));
        Ok(())
    }
}
