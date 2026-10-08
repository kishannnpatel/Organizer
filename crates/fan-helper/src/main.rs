//! `organizer-fan` : helper des ventilateurs.
//!
//! - `organizer-fan read` : lecture seule, sans droits ; affiche l'état en JSON.
//! - `organizer-fan serve --connect 127.0.0.1:PORT --token-file FICHIER` : lancé en root par
//!   l'application (mot de passe administrateur demandé par macOS). Il se connecte à l'app,
//!   prouve qu'il est le bon helper avec le jeton, puis n'accepte que `ping`, `set <id> <tr/min>`,
//!   `auto` et `quit`. Sans nouvelle de l'app pendant 5 s, connexion coupée, erreur ou fin :
//!   retour au mode automatique, puis il s'arrête.

// Hors macOS, le helper ne fait que répondre « pas de pilotage » : la logique des
// ventilateurs n'y sert qu'aux tests.
#![cfg_attr(not(target_os = "macos"), allow(dead_code, unused_imports))]

mod fans;
#[cfg(target_os = "macos")]
mod smc;

use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpStream};
use std::process::ExitCode;
use std::time::Duration;

use fans::Fan;

const USAGE: &str = "usage : organizer-fan read | organizer-fan serve --connect 127.0.0.1:PORT --token-file FICHIER";
const HEARTBEAT: Duration = Duration::from_secs(5);

fn json_fans(fans: &[Fan], controllable: bool, reason: &str) -> String {
    let list: Vec<String> = fans
        .iter()
        .map(|f| {
            format!(
                "{{\"id\":{},\"actual\":{:.0},\"min\":{:.0},\"max\":{:.0},\"target\":{},\"manual\":{}}}",
                f.id,
                f.actual,
                f.min,
                f.max,
                f.target.map_or("null".to_owned(), |t| format!("{t:.0}")),
                f.manual
            )
        })
        .collect();
    let reason = reason.replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        "{{\"fans\":[{}],\"controllable\":{controllable},\"reason\":\"{reason}\"}}",
        list.join(",")
    )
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

fn parse_serve_args(args: &[String]) -> Result<(SocketAddr, String), String> {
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
    let token = std::fs::read_to_string(token_file.ok_or(USAGE)?)
        .map_err(|e| format!("jeton illisible : {e}"))?
        .trim()
        .to_owned();
    if !valid_token(&token) {
        return Err("jeton invalide".to_owned());
    }
    Ok((address, token))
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
    let (address, token) = parse_serve_args(args)?;
    let smc = smc::AppleSmc::open().map_err(|e| e.to_string())?;
    // Le contrôleur remet tout en automatique dès sa création, et à sa destruction.
    let mut controller =
        fans::Controller::new(smc, std::thread::sleep).map_err(|e| e.to_string())?;
    let stream =
        TcpStream::connect_timeout(&address, Duration::from_secs(5)).map_err(|e| e.to_string())?;
    stream
        .set_read_timeout(Some(HEARTBEAT))
        .map_err(|e| e.to_string())?;
    let mut writer = stream.try_clone().map_err(|e| e.to_string())?;
    writeln!(writer, "hello {token}").map_err(|e| e.to_string())?;

    let mut lines = BufReader::new(stream).lines();
    // Fin de flux, silence de plus de 5 s ou erreur : on sort de la boucle, et le Drop du
    // contrôleur rend la main au constructeur.
    while let Some(Ok(line)) = lines.next() {
        let reply = match parse_command(&line) {
            Some(Command::Quit) => break,
            Some(Command::Ping) => Ok(()),
            Some(Command::Auto) => controller.auto(),
            Some(Command::Set(id, rpm)) => controller.set(id, rpm).map(|_| ()),
            None => {
                let _ = writeln!(writer, "{{\"error\":\"commande refusée\"}}");
                continue;
            }
        };
        let answer = match reply.and_then(|()| controller.fans()) {
            Ok(fans) => json_fans(&fans, true, ""),
            Err(error) => format!("{{\"error\":\"{}\"}}", error.to_string().replace('"', "'")),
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
