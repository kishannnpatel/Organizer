//! `organizer-fan` : helper des ventilateurs.
//!
//! - `organizer-fan read` : lecture seule, sans droits ; affiche l'état en JSON.
//! - `organizer-fan serve --connect 127.0.0.1:PORT --token-file FICHIER` : lancé en root par
//!   l'application (mot de passe administrateur demandé par macOS), depuis une copie installée
//!   dans `/Library/PrivilegedHelperTools` et vérifiée. Authentification dans les deux sens : il
//!   envoie `hello <jeton du helper>` et exige `ok <jeton de l'app>` (fichier `0600` que seul
//!   l'utilisateur et root peuvent lire), sinon il s'arrête. Ensuite, il n'accepte que `ping`,
//!   `set <id> <tr/min>`, `auto` et `quit`, en lignes courtes. Sans nouvelle de l'app pendant
//!   5 s, connexion coupée, erreur ou fin : retour au mode automatique, puis il s'arrête.

// Hors macOS, le helper ne fait que répondre « pas de pilotage » : la logique des
// ventilateurs n'y sert qu'aux tests.
#![cfg_attr(not(target_os = "macos"), allow(dead_code, unused_imports))]

mod fans;
#[cfg(target_os = "macos")]
mod smc;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::process::ExitCode;
use std::time::Duration;

use fans::Fan;

const USAGE: &str = "usage : organizer-fan read | organizer-fan serve --connect 127.0.0.1:PORT --token-file FICHIER";
const HEARTBEAT: Duration = Duration::from_secs(5);
/// Longueur maximale d'une ligne reçue : une commande tient en moins de 32 caractères.
const MAX_LINE: u64 = 160;

/// Chaîne JSON : guillemets, barres obliques inverses et caractères de contrôle échappés.
fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Nombre JSON ; une valeur non finie (lecture bizarre du SMC) devient `null`.
fn json_number(value: f32) -> String {
    if value.is_finite() {
        format!("{value:.0}")
    } else {
        "null".to_owned()
    }
}

fn json_fans(fans: &[Fan], controllable: bool, reason: &str) -> String {
    let list: Vec<String> = fans
        .iter()
        .map(|f| {
            format!(
                "{{\"id\":{},\"actual\":{},\"min\":{},\"max\":{},\"target\":{},\"manual\":{}}}",
                f.id,
                json_number(f.actual),
                json_number(f.min),
                json_number(f.max),
                f.target.map_or("null".to_owned(), json_number),
                f.manual
            )
        })
        .collect();
    format!(
        "{{\"fans\":[{}],\"controllable\":{controllable},\"reason\":{}}}",
        list.join(","),
        json_string(reason)
    )
}

fn json_error(message: &str) -> String {
    format!("{{\"error\":{}}}", json_string(message))
}

/// Lit une ligne d'au plus `MAX_LINE` octets ; `None` en fin de flux, erreur si trop longue
/// (un pair qui enverrait un flot sans fin de ligne ne fait pas grossir la mémoire de root).
fn read_line_bounded(reader: &mut impl BufRead) -> std::io::Result<Option<String>> {
    let mut line = Vec::new();
    let read = reader
        .by_ref()
        .take(MAX_LINE)
        .read_until(b'\n', &mut line)?;
    if read == 0 {
        return Ok(None);
    }
    if line.last() != Some(&b'\n') {
        return Err(std::io::Error::other("ligne trop longue ou coupée"));
    }
    line.pop();
    String::from_utf8(line)
        .map(Some)
        .map_err(|_| std::io::Error::other("ligne non UTF-8"))
}

/// Commande reçue de l'application.
#[derive(Debug, PartialEq)]
enum Command {
    Ping,
    Set(u8, f32),
    Auto,
    Quit,
}

fn parse_command(line: &str) -> Option<Command> {
    let mut words = line.split_whitespace();
    let command = match words.next()? {
        "ping" => Command::Ping,
        "auto" => Command::Auto,
        "quit" => Command::Quit,
        "set" => {
            let id = words.next()?.parse::<u8>().ok().filter(|id| *id < 10)?;
            let rpm = words
                .next()?
                .parse::<f32>()
                .ok()
                .filter(|r| r.is_finite())?;
            Command::Set(id, rpm)
        }
        _ => return None,
    };
    words.next().is_none().then_some(command)
}

fn valid_token(token: &str) -> bool {
    token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Les deux jetons du fichier : celui du helper (qu'il montre), celui de l'app (qu'il exige).
fn parse_tokens(text: &str) -> Result<(String, String), String> {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    match (lines.next(), lines.next(), lines.next()) {
        (Some(helper), Some(app), None)
            if valid_token(helper) && valid_token(app) && helper != app =>
        {
            Ok((helper.to_owned(), app.to_owned()))
        }
        _ => Err("jeton invalide".to_owned()),
    }
}

/// Lit le fichier de jetons sans suivre de lien, en vérifiant que c'est un fichier ordinaire,
/// et au plus 256 octets (root ne lit pas `/dev/zero` ni n'attend sur une FIFO).
fn read_token_file(path: &str) -> Result<String, String> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // O_NOFOLLOW | O_NONBLOCK (macOS) : refus d'un lien, pas d'attente sur une FIFO.
        #[cfg(target_os = "macos")]
        options.custom_flags(0x0100 | 0x0004);
        #[cfg(not(target_os = "macos"))]
        options.custom_flags(0o400_000 | 0o4000);
    }
    let file = options
        .open(path)
        .map_err(|e| format!("jeton illisible : {e}"))?;
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return Err("jeton : pas un fichier ordinaire".to_owned());
    }
    let mut text = String::new();
    file.take(256)
        .read_to_string(&mut text)
        .map_err(|e| format!("jeton illisible : {e}"))?;
    Ok(text)
}

fn parse_serve_args(args: &[String]) -> Result<(SocketAddr, String, String), String> {
    let (mut address, mut token_file) = (None, None);
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--connect" => address = it.next(),
            "--token-file" => token_file = it.next(),
            _ => return Err(USAGE.to_owned()),
        }
    }
    let address: SocketAddr = address
        .ok_or(USAGE)?
        .parse()
        .map_err(|_| "adresse invalide".to_owned())?;
    if !address.ip().is_loopback() {
        return Err("le helper ne parle qu'à l'application, sur cette machine".to_owned());
    }
    let (helper, app) = parse_tokens(&read_token_file(token_file.ok_or(USAGE)?)?)?;
    Ok((address, helper, app))
}

#[cfg(target_os = "macos")]
fn read() -> Result<String, String> {
    let mut smc = smc::AppleSmc::open().map_err(|e| e.to_string())?;
    let fans = fans::read_fans(&mut smc).map_err(|e| e.to_string())?;
    let controllable = fans::controllable(&mut smc);
    let reason = if fans.is_empty() {
        "Ce Mac n'a pas de ventilateur."
    } else if controllable {
        "Pilotable : le Mac demandera ton mot de passe administrateur."
    } else {
        "Ventilateurs visibles mais pas pilotables sur ce modèle."
    };
    Ok(json_fans(&fans, controllable && !fans.is_empty(), reason))
}

#[cfg(not(target_os = "macos"))]
fn read() -> Result<String, String> {
    Ok(json_fans(
        &[],
        false,
        "Pilotage des ventilateurs disponible sur macOS uniquement pour l'instant.",
    ))
}

#[cfg(target_os = "macos")]
fn serve(args: &[String]) -> Result<(), String> {
    if !smc::is_root() {
        return Err("root requis pour écrire dans le SMC".to_owned());
    }
    // Un « Quitter » du Moniteur d'activité ou un `kill` ordinaire ne doit pas couper le
    // helper sans rendre la main : il s'arrête proprement (chien de garde, fin de connexion).
    smc::ignore_termination_signals();
    let (address, helper_token, app_token) = parse_serve_args(args)?;
    let stream =
        TcpStream::connect_timeout(&address, Duration::from_secs(5)).map_err(|e| e.to_string())?;
    stream
        .set_read_timeout(Some(HEARTBEAT))
        .map_err(|e| e.to_string())?;
    let mut writer = stream.try_clone().map_err(|e| e.to_string())?;
    writeln!(writer, "hello {helper_token}").map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(stream);
    // L'app doit prouver qu'elle a lu le fichier de jetons (0600) : un autre compte qui
    // aurait pris la place de l'app sur le port ne le peut pas.
    match read_line_bounded(&mut reader) {
        Ok(Some(line)) if line == format!("ok {app_token}") => {}
        _ => return Err("l'application ne s'est pas authentifiée".to_owned()),
    }
    // Le SMC est ouvert après la connexion : un échec est ainsi rapporté à l'app (affiché
    // à l'utilisateur) au lieu d'un silence. Le contrôleur remet tout en automatique dès sa
    // création, et à sa destruction.
    let mut controller = match smc::AppleSmc::open()
        .and_then(|smc| fans::Controller::new(smc, std::thread::sleep))
    {
        Ok(controller) => controller,
        Err(error) => {
            let message = format!("SMC : {error}");
            let _ = writeln!(writer, "{}", json_error(&message));
            return Err(message);
        }
    };

    // Fin de flux, silence de plus de 5 s, ligne trop longue ou erreur : on sort de la
    // boucle, et le contrôleur rend la main au constructeur.
    while let Ok(Some(line)) = read_line_bounded(&mut reader) {
        let reply = match parse_command(&line) {
            Some(Command::Quit) => break,
            Some(Command::Ping) => Ok(()),
            Some(Command::Auto) => controller.auto(),
            Some(Command::Set(id, rpm)) => controller.set(id, rpm).map(|_| ()),
            None => {
                let _ = writeln!(writer, "{}", json_error("commande refusée"));
                continue;
            }
        };
        let answer = match reply.and_then(|()| controller.fans()) {
            Ok(fans) => json_fans(&fans, true, ""),
            Err(error) => json_error(&error.to_string()),
        };
        if writeln!(writer, "{answer}").is_err() {
            break;
        }
    }
    controller.auto().map_err(|e| e.to_string())
}

#[cfg(not(target_os = "macos"))]
fn serve(args: &[String]) -> Result<(), String> {
    let _ = parse_serve_args(args)?;
    Err("pilotage disponible sur macOS uniquement pour l'instant".to_owned())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("read") if args.len() == 1 => read().map(|json| println!("{json}")),
        Some("serve") => serve(&args[1..]),
        _ => Err(USAGE.to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("organizer-fan : {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_four_commands_are_understood() {
        assert_eq!(parse_command("ping"), Some(Command::Ping));
        assert_eq!(parse_command("set 0 2400"), Some(Command::Set(0, 2400.0)));
        assert_eq!(parse_command("auto"), Some(Command::Auto));
        assert_eq!(parse_command("quit"), Some(Command::Quit));
        for refused in [
            "",
            "set",
            "set 0",
            "set x 2",
            "set 0 NaN",
            "set 0 inf",
            "set 12 3",
            "ping now",
            "rm -rf /",
        ] {
            assert_eq!(parse_command(refused), None, "{refused}");
        }
    }

    #[test]
    fn the_helper_only_talks_to_this_machine() {
        let args = |a: &str| {
            vec![
                "--connect".to_owned(),
                a.to_owned(),
                "--token-file".to_owned(),
                "/nonexistent".to_owned(),
            ]
        };
        assert!(
            parse_serve_args(&args("10.0.0.2:4000")).is_err_and(|e| e.contains("cette machine"))
        );
        assert!(parse_serve_args(&args("127.0.0.1:4000")).is_err_and(|e| e.contains("jeton")));
        assert!(valid_token(&"a1".repeat(32)));
        assert!(!valid_token("root:*:0:0"));
    }

    #[test]
    fn both_tokens_are_required_and_distinct() {
        let (h, a) = ("a1".repeat(32), "b2".repeat(32));
        assert_eq!(
            parse_tokens(&format!("{h}\n{a}\n")),
            Ok((h.clone(), a.clone()))
        );
        assert!(parse_tokens(&h).is_err());
        assert!(parse_tokens(&format!("{h}\n{h}")).is_err());
        assert!(parse_tokens(&format!("{h}\n{a}\n{a}")).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn the_token_file_is_never_followed_through_a_link() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("organizer-test-jeton-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let real = dir.join("vrai");
        std::fs::write(&real, format!("{}\n{}", "a1".repeat(32), "b2".repeat(32)))?;
        let link = dir.join("lien");
        let _ = std::os::unix::fs::symlink(&real, &link);
        assert!(read_token_file(&link.to_string_lossy()).is_err());
        assert!(read_token_file(&real.to_string_lossy()).is_ok());
        assert!(read_token_file("/dev/zero").is_err());
        Ok(())
    }

    #[test]
    fn a_line_without_end_is_refused_instead_of_filling_memory() {
        let mut long = std::io::Cursor::new(vec![b'x'; 10_000]);
        assert!(read_line_bounded(&mut long).is_err());
        let mut ok = std::io::Cursor::new(b"ping\nauto\n".to_vec());
        assert_eq!(
            read_line_bounded(&mut ok).ok().flatten().as_deref(),
            Some("ping")
        );
        assert_eq!(
            read_line_bounded(&mut ok).ok().flatten().as_deref(),
            Some("auto")
        );
        assert_eq!(read_line_bounded(&mut ok).ok().flatten(), None);
    }

    #[test]
    fn odd_values_and_messages_stay_valid_json() {
        let fan = Fan {
            id: 0,
            actual: f32::NAN,
            min: 1200.0,
            max: f32::INFINITY,
            target: Some(f32::NAN),
            manual: true,
        };
        let json = json_fans(&[fan], true, "a\\b\u{1}");
        assert!(
            json.contains("\"actual\":null")
                && json.contains("\"max\":null")
                && json.contains("\"target\":null")
        );
        assert!(json.contains("a\\\\b\\u0001"));
        assert_eq!(json_error("dit \"non\""), "{\"error\":\"dit \\\"non\\\"\"}");
    }

    #[test]
    fn the_status_is_valid_json() {
        let fan = Fan {
            id: 0,
            actual: 2317.4,
            min: 1200.0,
            max: 6000.0,
            target: None,
            manual: false,
        };
        assert_eq!(
            json_fans(&[fan], true, "dit \"oui\""),
            "{\"fans\":[{\"id\":0,\"actual\":2317,\"min\":1200,\"max\":6000,\"target\":null,\"manual\":false}],\"controllable\":true,\"reason\":\"dit \\\"oui\\\"\"}"
        );
    }
}
