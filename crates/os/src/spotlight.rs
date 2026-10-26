//! Index Spotlight de macOS (`mdfind`), en lecture seule : trouve aussi les PDF et le texte
//! des images. Ailleurs, aucune trouvaille. Délai plafonné : une question ne bloque jamais.

use std::path::PathBuf;
#[cfg(target_os = "macos")]
use std::time::{Duration, Instant};

use organizer_core::assistant::Spotlight;

/// Recherche dans l'index du système.
pub struct SystemSpotlight;

/// Texte utilisable dans une requête Spotlight : guillemets, barres et jokers retirés.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn sanitize(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(c, '"' | '\\' | '*' | '\''))
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Première adresse d'une sortie `mdls -raw -name kMDItemWhereFroms` : `("https://…", …)`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn first_address(raw: &str) -> Option<String> {
    let start = raw.find('"')? + 1;
    let end = start + raw[start..].find('"')?;
    let address = raw[start..end].trim();
    (!address.is_empty()).then(|| address.to_owned())
}

/// Sortie d'un outil du système, ou rien s'il ne répond pas dans les 5 secondes.
#[cfg(target_os = "macos")]
fn run(program: &str, args: &[&str]) -> Option<String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let mut child = Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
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

#[cfg(target_os = "macos")]
fn mdfind(args: &[&str]) -> Vec<PathBuf> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let Ok(mut child) = Command::new("/usr/bin/mdfind")
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return Vec::new();
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Vec::new();
            }
        }
    }
    let mut output = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        let _ = stdout.read_to_string(&mut output);
    }
    output
        .lines()
        .filter(|l| !l.is_empty())
        .take(200)
        .map(PathBuf::from)
        .collect()
}

impl Spotlight for SystemSpotlight {
    #[cfg(target_os = "macos")]
    fn by_name(&self, query: &str) -> Vec<PathBuf> {
        let query = sanitize(query);
        if query.chars().count() < 2 {
            return Vec::new();
        }
        mdfind(&["-name", &query])
    }

    #[cfg(target_os = "macos")]
    fn by_content(&self, text: &str) -> Vec<PathBuf> {
        let text = sanitize(text);
        if text.chars().count() < 2 {
            return Vec::new();
        }
        mdfind(&[&format!("kMDItemTextContent == \"*{text}*\"cd")])
    }

    #[cfg(target_os = "macos")]
    fn by_origin(&self, site: &str) -> Vec<(PathBuf, String)> {
        let site = sanitize(site);
        if site.chars().count() < 2 {
            return Vec::new();
        }
        mdfind(&[&format!("kMDItemWhereFroms == \"*{site}*\"cd")])
            .into_iter()
            .take(30)
            .filter_map(|path| {
                let raw = run(
                    "/usr/bin/mdls",
                    &[
                        "-raw",
                        "-name",
                        "kMDItemWhereFroms",
                        &path.to_string_lossy(),
                    ],
                )?;
                Some((path, first_address(&raw)?))
            })
            .collect()
    }

    #[cfg(not(target_os = "macos"))]
    fn by_name(&self, _: &str) -> Vec<PathBuf> {
        Vec::new()
    }

    #[cfg(not(target_os = "macos"))]
    fn by_content(&self, _: &str) -> Vec<PathBuf> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_download_address_is_read_from_mdls() {
        let raw =
            "(\n    \"https://wwwd.caf.fr/attestation.pdf\",\n    \"https://wwwd.caf.fr/\"\n)";
        assert_eq!(
            first_address(raw).as_deref(),
            Some("https://wwwd.caf.fr/attestation.pdf")
        );
        assert_eq!(first_address("(null)"), None);
    }

    #[test]
    fn a_query_cannot_break_out_of_its_quotes() {
        assert_eq!(sanitize("code \"wifi\" *\\ l'ami"), "code wifi  lami");
        assert_eq!(SystemSpotlight.by_content("\""), Vec::<PathBuf>::new());
    }
}
