//! Lancer un outil du système (`mdls`, `tmutil`, `plutil`…) et lire sa sortie, avec un délai
//! plafonné : une page de l'application ne reste jamais bloquée.

#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Sortie standard de `program`, ou `None` s'il échoue ou ne répond pas dans les 5 secondes.
pub(crate) fn run(program: &str, args: &[&str]) -> Option<String> {
    run_within(program, args, Duration::from_secs(5))
}

/// Comme [`run`], avec un autre délai. `None` aussi si le programme sort en erreur.
pub(crate) fn run_within(program: &str, args: &[&str], limit: Duration) -> Option<String> {
    let mut child = Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return None,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut output = String::new();
    child.stdout.take()?.read_to_string(&mut output).ok()?;
    Some(output)
}
