//! Ventilateurs, côté application (SPEC §3.10). L'application n'écrit jamais elle-même dans
//! le SMC : elle lit par le helper `organizer-fan read` (sans droits) et, pour le mode manuel,
//! lance `organizer-fan serve` en root après le mot de passe administrateur demandé par macOS.
//!
//! Ce qui tourne en root n'est pas le helper du paquet de l'app (modifiable par l'utilisateur),
//! mais une copie installée par root dans `/Library/PrivilegedHelperTools`, dont l'empreinte
//! SHA-256 est comparée, par root, à celle inscrite dans l'app à la compilation (`build.rs`).
//!
//! Le helper se connecte à l'application (127.0.0.1, port choisi au hasard). Authentification
//! dans les deux sens, avec deux jetons à usage unique d'un fichier `0600` : il montre le sien,
//! l'app répond avec le sien. Puis il reçoit un battement de cœur chaque seconde.
//! Retour au mode automatique : sur demande, à la fermeture de l'app, si elle plante ou se
//! fige (5 s sans battement), si l'interface ne donne plus signe de vie (60 s), au-delà de
//! 95 °C, et au démarrage du helper.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

/// Seuil de température au-delà duquel la main est rendue au constructeur.
const MAX_CELSIUS: f32 = 95.0;
/// Sans nouvelle de l'interface depuis ce délai (elle interroge toutes les 5 s), le mode
/// automatique est rétabli : une fenêtre figée ne garde pas le ventilateur en manuel.
const UI_SILENCE: Duration = Duration::from_secs(60);
/// Copie root du helper, seule lancée avec les droits administrateur.
const INSTALLED_HELPER: &str = "/Library/PrivilegedHelperTools/fr.kishanpatel.organizer.fan";
/// Empreinte SHA-256 du helper compilé avec cette version de l'app (vide : inconnue).
const HELPER_SHA256: &str = env!("ORGANIZER_FAN_SHA256");
/// Longueur maximale d'une réponse du helper.
const MAX_REPLY: u64 = 16 * 1024;

/// Un nombre lu par le helper ; `null` (lecture bizarre du SMC) devient 0.
fn number_or_zero<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
    Ok(Option::<f32>::deserialize(d)?.unwrap_or(0.0))
}

/// Un ventilateur, tel que le helper le décrit.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Fan {
    pub id: u8,
    #[serde(deserialize_with = "number_or_zero")]
    pub actual: f32,
    #[serde(deserialize_with = "number_or_zero")]
    pub min: f32,
    #[serde(deserialize_with = "number_or_zero")]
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
    /// Vrai si au moins un ventilateur est en mode manuel.
    manual: bool,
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
        (&mut self.reader)
            .take(MAX_REPLY)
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
pub struct FanState {
    session: Arc<Mutex<Option<Session>>>,
    /// Dernier signe de vie de l'interface (`mac_glance`, `fans_read`).
    ui_seen: Arc<Mutex<Instant>>,
}

impl Default for FanState {
    fn default() -> Self {
        Self {
            session: Arc::default(),
            ui_seen: Arc::new(Mutex::new(Instant::now())),
        }
    }
}

impl FanState {
    fn ui_alive(&self) {
        *self.ui_seen.lock().unwrap_or_else(|p| p.into_inner()) = Instant::now();
    }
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
        manual: status.fans.iter().any(|f| f.manual),
        fans: status.fans,
        controllable: status.controllable,
        reason: status.reason,
        session,
        conflicts,
    }
}

/// Ce qu'affiche la page selon l'état : manuel actif, ou automatique avec le helper encore
/// connecté (le mode manuel reste disponible sans redemander le mot de passe).
fn session_reason(fans: &[Fan]) -> String {
    if fans.iter().any(|f| f.manual) {
        "Mode manuel actif : retour automatique à la fermeture, si l'app se fige, ou au-delà de 95 °C.".into()
    } else {
        "Automatique : le Mac décide. Le mode manuel reste disponible sans redemander le mot de passe tant qu'Organizer est ouvert.".into()
    }
}

/// État des ventilateurs.
#[tauri::command(async)]
pub fn fans_read(state: tauri::State<'_, FanState>) -> Result<FansDto, String> {
    state.ui_alive();
    let mut guard = lock(&state);
    if let Some(session) = guard.as_mut() {
        match session.send("ping") {
            Ok(fans) => {
                return Ok(dto(
                    HelperStatus {
                        reason: session_reason(&fans),
                        fans,
                        controllable: true,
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
    state.ui_alive();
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

/// Commande lancée en root : installe une copie du helper appartenant à root, vérifie son
/// empreinte (par root, sur la copie que l'utilisateur ne peut plus modifier), puis la lance.
/// Une copie qui ne correspond pas est retirée et rien n'est lancé. `/sbin/sha256` est un
/// binaire du système (pas un script Perl, que l'environnement pourrait détourner) ; s'il
/// manque (macOS ancien), la vérification échoue et rien n'est lancé.
fn root_command(helper: &Path, token_path: &Path, port: u16, digest: &str) -> String {
    let installed = shell_quote(Path::new(INSTALLED_HELPER));
    format!(
        "/usr/bin/install -d -o root -g wheel -m 0755 /Library/PrivilegedHelperTools \
         && /usr/bin/install -o root -g wheel -m 0755 {source} {installed} \
         && [ \"$(/sbin/sha256 -q {installed})\" = {digest} ] \
         || {{ /bin/rm -f {installed}; exit 3; }}; \
         {installed} serve --connect 127.0.0.1:{port} --token-file {token} > /dev/null 2>&1 &",
        source = shell_quote(helper),
        token = shell_quote(token_path),
    )
}

/// Vérifie le helper du paquet avant de demander le mot de passe : s'il a été remplacé,
/// on refuse tout de suite (root revérifie de toute façon sa propre copie).
fn checked_helper() -> Result<PathBuf, String> {
    let helper = helper_path()?;
    let bytes = std::fs::read(&helper).map_err(|e| format!("helper illisible : {e}"))?;
    if HELPER_SHA256.len() != 64 || crate::sha256::hex(&bytes) != HELPER_SHA256 {
        return Err("Le helper des ventilateurs a été modifié depuis l'installation : le mode manuel est refusé. Réinstalle Organizer.".into());
    }
    Ok(helper)
}

/// Attend que le vrai helper se présente, jusqu'à l'échéance. Une connexion qui ne montre
/// pas le bon jeton est fermée, et l'on continue d'attendre (le port reste à nous).
fn accept_helper(
    listener: &TcpListener,
    helper_token: &str,
    app_token: &str,
    deadline: Instant,
) -> Result<Session, String> {
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    loop {
        match listener.accept() {
            Ok((stream, peer)) if peer.ip().is_loopback() => {
                if let Some(session) = handshake(stream, helper_token, app_token) {
                    return Ok(session);
                }
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                return Err("Le helper ne s'est pas présenté à temps : le ventilateur reste en automatique.".into());
            }
            Err(e) => return Err(format!("le helper ne s'est pas présenté : {e}")),
        }
    }
}

fn handshake(stream: TcpStream, helper_token: &str, app_token: &str) -> Option<Session> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut hello = String::new();
    (&mut reader).take(200).read_line(&mut hello).ok()?;
    if hello.trim_end() != format!("hello {helper_token}") {
        return None;
    }
    let mut writer = stream;
    writeln!(writer, "ok {app_token}").ok()?;
    writer
        .set_read_timeout(Some(Duration::from_secs(10)))
        .ok()?;
    Some(Session {
        writer,
        reader,
        last: Vec::new(),
    })
}

/// Lance le helper en root (mot de passe administrateur) et attend qu'il se présente.
fn start_session(app: &AppHandle) -> Result<Session, String> {
    if !cfg!(target_os = "macos") {
        return Err(
            "Le pilotage des ventilateurs n'est disponible que sur macOS pour l'instant.".into(),
        );
    }
    let helper = checked_helper()?;
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let (helper_token, app_token) = (random_token()?, random_token()?);
    let token_path = dir.join("fan-token");
    write_private(&token_path, &format!("{helper_token}\n{app_token}\n"))?;
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();

    let command = root_command(&helper, &token_path, port, HELPER_SHA256);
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
        let _ = write_private(&token_path, "");
        let error = String::from_utf8_lossy(&output.stderr);
        return Err(if error.contains("-128") {
            "Mot de passe annulé : le ventilateur reste en automatique.".into()
        } else if error.trim_end().ends_with("(3)") {
            "La copie du helper ne correspond pas à l'empreinte attendue : rien n'a été lancé."
                .into()
        } else {
            format!("Le helper n'a pas pu démarrer : {}", error.trim())
        });
    }

    let session = accept_helper(
        &listener,
        &helper_token,
        &app_token,
        Instant::now() + Duration::from_secs(10),
    );
    // Les jetons ont servi (ou ne serviront plus) : on les efface du fichier.
    let _ = write_private(&token_path, "");
    session
}

/// Message après l'arrêt du helper, confirmé par une relecture des ventilateurs.
fn after_helper_stopped() -> String {
    let still_manual = read_helper().is_ok_and(|s| s.fans.iter().any(|f| f.manual));
    if still_manual {
        "Le helper s'est arrêté et un ventilateur est encore en manuel : clique « Automatique » pour rendre la main au Mac.".into()
    } else {
        "Le helper s'est arrêté : le Mac a repris la main.".into()
    }
}

/// Battement de cœur : une fois par seconde tant que la session vit ; surveille la température
/// et les signes de vie de l'interface.
fn heartbeat(app: AppHandle, shared: Arc<Mutex<Option<Session>>>, ui_seen: Arc<Mutex<Instant>>) {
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
            let ui_silent = ui_seen.lock().is_ok_and(|seen| seen.elapsed() > UI_SILENCE);
            // Interface muette : retour à l'automatique, mais le helper reste connecté pour
            // ne pas redemander le mot de passe au prochain passage en manuel.
            if ui_silent && session.last.iter().any(|f| f.manual) {
                let _ = session.send("auto");
                let _ = app.emit(
                    "ventilateur",
                    "L'interface ne répondait plus : mode automatique rétabli par sécurité.",
                );
            }
            if session.send("ping").is_err() {
                *guard = None;
                drop(guard);
                let _ = app.emit("ventilateur", after_helper_stopped());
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
        state.ui_alive();
        let mut guard = lock(&state);
        if guard.is_none() {
            *guard = Some(session);
            heartbeat(app.clone(), state.session.clone(), state.ui_seen.clone());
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

/// Rend la main au mode automatique du constructeur. Le helper reste connecté jusqu'à la
/// fermeture de l'app : repasser en manuel ne redemande pas le mot de passe. Si un ventilateur
/// est resté en manuel sans session (helper tué), un helper est relancé le temps de le rendre :
/// il remet tout en automatique dès son démarrage.
#[tauri::command(async)]
pub fn fans_auto(app: AppHandle, state: tauri::State<'_, FanState>) -> Result<FansDto, String> {
    {
        let mut guard = lock(&state);
        if let Some(session) = guard.as_mut() {
            match session.send("auto") {
                Ok(fans) => {
                    return Ok(dto(
                        HelperStatus {
                            reason: session_reason(&fans),
                            fans,
                            controllable: true,
                            error: None,
                        },
                        true,
                    ));
                }
                // Helper perdu : on continue comme sans session.
                Err(_) => *guard = None,
            }
        }
    }
    let status = read_helper()?;
    let stranded = status.fans.iter().any(|f| f.manual);
    if stranded && organizer_os::health::other_fan_controllers().is_empty() {
        let mut session = start_session(&app)?;
        let _ = session.send("auto");
        let _ = writeln!(session.writer, "quit");
        return Ok(dto(read_helper()?, false));
    }
    Ok(dto(status, false))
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
    fn only_a_verified_root_copy_of_the_helper_is_run() {
        let digest = "ab".repeat(32);
        let command = root_command(
            Path::new("/Applications/Organizer.app/Contents/MacOS/organizer-fan"),
            Path::new("/Users/x/Library/Application Support/o/fan-token"),
            4242,
            &digest,
        );
        let installed = format!("'{INSTALLED_HELPER}'");
        assert!(command.contains(&format!("-o root -g wheel -m 0755 '/Applications/Organizer.app/Contents/MacOS/organizer-fan' {installed}")));
        assert!(command.contains(&format!("= {digest} ]")));
        assert!(command.contains(&format!("|| {{ /bin/rm -f {installed}; exit 3; }}")));
        // Le binaire lancé est la copie root, jamais celui du paquet.
        assert!(command.contains(&format!("; {installed} serve --connect 127.0.0.1:4242 --token-file '/Users/x/Library/Application Support/o/fan-token'")));
        assert!(!command.contains("Contents/MacOS/organizer-fan' serve"));
    }

    #[test]
    fn a_stranger_on_the_port_is_ignored_and_the_real_helper_still_gets_in()
    -> Result<(), Box<dyn std::error::Error>> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        let (helper_token, app_token) = ("a1".repeat(32), "b2".repeat(32));
        let expected = format!("ok {app_token}");
        let helper = format!("hello {helper_token}");
        let peers = std::thread::spawn(move || -> std::io::Result<String> {
            // Un intrus se présente d'abord, sans le bon jeton : il ne reçoit rien.
            let mut intruder = TcpStream::connect(address)?;
            writeln!(intruder, "hello {}", "c3".repeat(32))?;
            // Puis le vrai helper, qui doit recevoir le jeton de l'app.
            let mut real = TcpStream::connect(address)?;
            writeln!(real, "{helper}")?;
            let mut answer = String::new();
            BufReader::new(real).read_line(&mut answer)?;
            Ok(answer)
        });
        let session = accept_helper(
            &listener,
            &helper_token,
            &app_token,
            Instant::now() + Duration::from_secs(5),
        );
        assert!(session.is_ok());
        let answer = peers.join().map_err(|_| "fil en panique")??;
        assert_eq!(answer.trim_end(), expected);
        Ok(())
    }

    #[test]
    fn a_helper_that_never_comes_is_given_up_at_the_deadline() -> std::io::Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let session = accept_helper(&listener, "x", "y", Instant::now());
        assert!(session.is_err_and(|e| e.contains("à temps")));
        Ok(())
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
        let odd: HelperStatus = serde_json::from_str(
            r#"{"fans":[{"id":0,"actual":null,"min":1200,"max":null,"target":null,"manual":true}],"controllable":true,"reason":""}"#,
        )?;
        assert_eq!((odd.fans[0].actual, odd.fans[0].max), (0.0, 0.0));
        Ok(())
    }
}
