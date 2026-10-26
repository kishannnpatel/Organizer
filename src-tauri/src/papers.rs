//! Mes papiers : les pièces d'identité retrouvées dans les dossiers habituels et leur date
//! d'expiration, lue sur ce Mac par la reconnaissance de texte d'Apple (rien ne part sur le
//! réseau). Seuls le chemin, le type de pièce et la date sont gardés, dans `papiers.json`.
//! Les fichiers ne sont jamais modifiés.

use std::path::Path;

use organizer_core::analysis;
use organizer_core::exec::civil_date;
use organizer_core::papers::{self, Found, PaperKind};
use organizer_os::NativeCloud;
use serde::{Deserialize, Serialize};

use crate::{AppState, relative, resolve_root, unix};

const FILE: &str = "papiers.json";
/// Dernier rappel préparé pour Calendrier.
pub(crate) const REMINDER_FILE: &str = "rappel.ics";
/// Documents lus au plus par recherche (quelques secondes chacun) ; les autres le seront à
/// la suivante.
const MAX_READ: usize = 30;
const BUDGET: std::time::Duration = std::time::Duration::from_secs(90);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Paper {
    path: String,
    size: u64,
    modified: u64,
    kind: Option<PaperKind>,
    expires: Option<String>,
    found: Option<Found>,
    /// Le document a été lu (sinon : pas encore, faute de temps).
    read: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Stored {
    at_unix: u64,
    complete: bool,
    papers: Vec<Paper>,
}

#[derive(Debug, Serialize)]
pub struct PaperDto {
    path: String,
    /// Chemin depuis le dossier personnel.
    shown: String,
    kind: Option<&'static str>,
    expires: Option<String>,
    found: Option<Found>,
    read: bool,
}

#[derive(Debug, Serialize)]
pub struct PapersDto {
    /// Date de la dernière recherche (`None` : jamais cherché).
    at_unix: Option<u64>,
    complete: bool,
    papers: Vec<PaperDto>,
}

fn load(path: &Path) -> Result<Stored, String> {
    match std::fs::read_to_string(path) {
        Ok(text) if text.trim().is_empty() => Ok(Stored::default()),
        Ok(text) => {
            serde_json::from_str(&text).map_err(|e| format!("liste des papiers illisible : {e}"))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Stored::default()),
        Err(error) => Err(error.to_string()),
    }
}

fn save(path: &Path, stored: &Stored) -> Result<(), String> {
    let text = serde_json::to_string(stored).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| format!("{FILE} : {e}"))
}

fn dto(state: &AppState, stored: &Stored) -> Result<PapersDto, String> {
    let home = resolve_root(state, "~")?;
    let mut papers: Vec<PaperDto> = stored
        .papers
        .iter()
        .map(|p| PaperDto {
            path: p.path.clone(),
            shown: relative(&home, Path::new(&p.path)),
            kind: p.kind.map(PaperKind::label),
            expires: p.expires.clone(),
            found: p.found,
            read: p.read,
        })
        .collect();
    // Les plus proches de l'expiration d'abord ; sans date, à la fin.
    papers.sort_by(|a, b| match (&a.expires, &b.expires) {
        (Some(x), Some(y)) => x.cmp(y),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.shown.cmp(&b.shown),
    });
    Ok(PapersDto {
        at_unix: (stored.at_unix > 0).then_some(stored.at_unix),
        complete: stored.complete,
        papers,
    })
}

/// Les papiers trouvés lors de la dernière recherche (rien n'est relu).
#[tauri::command(async)]
pub fn papers_status(state: tauri::State<'_, AppState>) -> Result<PapersDto, String> {
    dto(&state, &load(&state.data_dir.join(FILE))?)
}

/// Cherche les pièces d'identité dans les dossiers habituels et lit leur date d'expiration.
#[tauri::command(async)]
pub fn papers_scan(state: tauri::State<'_, AppState>) -> Result<PapersDto, String> {
    scan(
        &state,
        &organizer_os::ocr::recognize,
        std::time::SystemTime::now(),
    )
}

pub(crate) fn scan(
    state: &AppState,
    recognize: &dyn Fn(&Path) -> Option<Vec<String>>,
    now: std::time::SystemTime,
) -> Result<PapersDto, String> {
    let home = resolve_root(state, "~")?;
    let roots = analysis::usual_folders(&home);
    let rules = state.rules()?;
    let file = state.data_dir.join(FILE);
    let previous = load(&file).unwrap_or_default();
    let deadline = std::time::Instant::now() + BUDGET;
    let mut stored = Stored {
        at_unix: unix(now),
        complete: true,
        papers: Vec::new(),
    };
    let mut reads = 0;
    // Fichiers présents sur ce Mac seulement (pas de téléchargement iCloud déclenché), hors
    // des dossiers constitués par Organizer (copies).
    for entry in analysis::local_files(&roots, &rules, &NativeCloud) {
        let Some(named) = papers::candidate(&entry.path) else {
            continue;
        };
        let path = entry.path.to_string_lossy().into_owned();
        let modified = std::fs::metadata(&entry.path)
            .and_then(|m| m.modified())
            .map_or(0, unix);
        // Déjà lu et inchangé, ou date saisie : rien à relire.
        if let Some(known) = previous.papers.iter().find(|p| {
            p.path == path
                && p.size == entry.identity.size
                && p.modified == modified
                && (p.read || p.found == Some(Found::Typed))
        }) {
            stored.papers.push(known.clone());
            continue;
        }
        let mut paper = Paper {
            path,
            size: entry.identity.size,
            modified,
            kind: Some(named),
            expires: None,
            found: None,
            read: false,
        };
        if reads >= MAX_READ || std::time::Instant::now() > deadline {
            stored.complete = false;
        } else {
            reads += 1;
            paper.read = true;
            if let Some(lines) = recognize(&entry.path) {
                let kind = papers::kind_in(&lines.join(" ")).or(Some(named));
                paper.kind = kind;
                if let Some(expiry) = papers::expiry(&lines, kind) {
                    paper.expires = Some(expiry.date);
                    paper.found = Some(expiry.found);
                }
            }
        }
        stored.papers.push(paper);
    }
    save(&file, &stored)?;
    dto(state, &stored)
}

/// Enregistre la date d'expiration tapée pour `path` (`None` : l'effacer).
#[tauri::command(async)]
pub fn paper_set_date(
    state: tauri::State<'_, AppState>,
    path: String,
    date: Option<String>,
) -> Result<PapersDto, String> {
    set_date(&state, &path, date)
}

pub(crate) fn set_date(
    state: &AppState,
    path: &str,
    date: Option<String>,
) -> Result<PapersDto, String> {
    let date = date.map(|d| d.trim().to_owned()).filter(|d| !d.is_empty());
    if date.as_deref().is_some_and(|d| !papers::valid_date(d)) {
        return Err("Date invalide : choisis un jour qui existe.".into());
    }
    let file = state.data_dir.join(FILE);
    let mut stored = load(&file)?;
    let paper = stored
        .papers
        .iter_mut()
        .find(|p| p.path == path)
        .ok_or("Ce papier n'est plus dans la liste : cherche à nouveau.")?;
    paper.found = date.as_ref().map(|_| Found::Typed);
    paper.expires = date;
    save(&file, &stored)?;
    dto(state, &stored)
}

/// Prépare un rappel quatre mois avant l'expiration et l'ouvre dans Calendrier, qui demande
/// dans quel calendrier l'ajouter.
#[tauri::command(async)]
pub fn paper_reminder(state: tauri::State<'_, AppState>, path: String) -> Result<(), String> {
    let ics = reminder(&state, &path, std::time::SystemTime::now())?;
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("/usr/bin/open")
            .args(["-a", "Calendar"])
            .arg(&ics)
            .status()
            .map_err(|e| format!("Impossible d'ouvrir Calendrier : {e}"))
            .and_then(|s| {
                s.success()
                    .then_some(())
                    .ok_or_else(|| "Calendrier n'a pas pu ouvrir le rappel.".to_owned())
            })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = ics;
        Err("Le rappel dans Calendrier n'existe que sur macOS.".into())
    }
}

pub(crate) fn reminder(
    state: &AppState,
    path: &str,
    now: std::time::SystemTime,
) -> Result<std::path::PathBuf, String> {
    let stored = load(&state.data_dir.join(FILE))?;
    let paper = stored
        .papers
        .iter()
        .find(|p| p.path == path)
        .ok_or("Ce papier n'est plus dans la liste : cherche à nouveau.")?;
    let (Some(kind), Some(expires)) = (paper.kind, paper.expires.as_deref()) else {
        return Err("Indique d'abord la date d'expiration.".into());
    };
    let today = civil_date(unix(now));
    let on = papers::reminder(expires, &today).ok_or("Date d'expiration invalide.")?;
    let stamp = format!("{}T000000Z", today.replace('-', ""));
    let name = Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ics = state.data_dir.join(REMINDER_FILE);
    std::fs::write(
        &ics,
        papers::calendar_event(kind, expires, &on, &name, &stamp),
    )
    .map_err(|e| format!("{REMINDER_FILE} : {e}"))?;
    Ok(ics)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn papers_are_found_read_once_and_corrected_by_hand() -> Result<(), Box<dyn std::error::Error>>
    {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let home = dir.path().canonicalize()?;
        let state = crate::tests::test_state(&home)?;
        std::fs::create_dir_all(home.join("Documents/Papiers"))?;
        std::fs::write(home.join("Documents/Papiers/passeport.jpg"), "scan")?;
        std::fs::write(home.join("Documents/Papiers/CNI recto.pdf"), "scan")?;
        std::fs::write(home.join("Documents/Papiers/facture.pdf"), "facture")?;
        let before = std::fs::read(home.join("Documents/Papiers/passeport.jpg"))?;
        let reads = std::cell::Cell::new(0);
        let ocr = |path: &Path| {
            reads.set(reads.get() + 1);
            path.ends_with("passeport.jpg").then(|| {
                vec![
                    "PASSEPORT".to_owned(),
                    "Date d'expiration : 12 03 2031".to_owned(),
                ]
            })
        };

        let found = scan(&state, &ocr, std::time::SystemTime::now())?;
        assert_eq!(found.papers.len(), 2, "la facture n'est pas un papier");
        assert_eq!(found.papers[0].expires.as_deref(), Some("2031-03-12"));
        assert_eq!(found.papers[0].kind, Some("Passeport"));
        assert_eq!(
            found.papers[1].expires, None,
            "carte non lue : date à saisir"
        );
        assert_eq!(reads.get(), 2);
        assert_eq!(
            std::fs::read(home.join("Documents/Papiers/passeport.jpg"))?,
            before
        );

        // Rien n'a changé : rien n'est relu.
        scan(&state, &ocr, std::time::SystemTime::now())?;
        assert_eq!(reads.get(), 2);

        let card = found.papers[1].path.clone();
        assert!(set_date(&state, &card, Some("2031-02-30".into())).is_err());
        let typed = set_date(&state, &card, Some("2030-01-15".into()))?;
        let paper = typed
            .papers
            .iter()
            .find(|p| p.path == card)
            .ok_or("carte")?;
        assert_eq!(paper.expires.as_deref(), Some("2030-01-15"));
        assert_eq!(paper.found, Some(Found::Typed));
        // La date saisie survit à une nouvelle recherche.
        let again = scan(&state, &ocr, std::time::SystemTime::now())?;
        assert!(
            again
                .papers
                .iter()
                .any(|p| p.path == card && p.found == Some(Found::Typed))
        );

        let ics = reminder(&state, &card, std::time::SystemTime::now())?;
        let text = std::fs::read_to_string(ics)?;
        assert!(
            text.contains("SUMMARY:Renouveler : Carte d'identité"),
            "{text}"
        );
        assert!(text.contains("DTSTART;VALUE=DATE:20290915"), "{text}");
        Ok(())
    }
}
