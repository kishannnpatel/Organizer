//! « Ce que tu perdrais si ton Mac tombait en panne aujourd'hui » : les fichiers des dossiers
//! habituels qui ne sont ni dans iCloud, ni dans une sauvegarde Time Machine (modifiés depuis
//! la dernière). Lecture seule. Les sorties des outils du système (`tmutil`, `plutil`) sont
//! lues ici, sans les lancer : l'adaptateur de `organizer-os` s'en charge.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::forbidden::ForbiddenRules;
use crate::scan::{Depth, scan};

/// Ce que Time Machine dit de lui-même.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TimeMachine {
    /// Noms des disques de sauvegarde configurés.
    pub destinations: Vec<String>,
    /// Fin de la dernière sauvegarde réussie connue.
    pub last_backup: Option<SystemTime>,
}

/// Noms des destinations dans la sortie de `tmutil destinationinfo` (« Name : Sauvegarde »).
/// « No destinations configured. » donne une liste vide.
pub fn destinations(tmutil: &str) -> Vec<String> {
    tmutil
        .lines()
        .filter_map(|line| {
            let (key, value) = line.split_once(':')?;
            (key.trim() == "Name").then(|| value.trim().to_owned())
        })
        .filter(|name| !name.is_empty())
        .collect()
}

/// Date la plus récente parmi les `SnapshotDates` des préférences de Time Machine, converties
/// en XML par `plutil` (`<date>2026-10-25T10:12:00Z</date>`).
pub fn last_snapshot(preferences_xml: &str) -> Option<SystemTime> {
    let start = preferences_xml.find("<key>SnapshotDates</key>")?;
    preferences_xml[start..]
        .split("<date>")
        .skip(1)
        .filter_map(|chunk| chunk.split("</date>").next())
        .filter_map(parse_iso_utc)
        .max()
}

/// « 2026-10-25T10:12:00Z » → instant (UTC). `None` si la date est mal formée.
pub fn parse_iso_utc(text: &str) -> Option<SystemTime> {
    let text = text.trim().strip_suffix('Z')?;
    let (date, time) = text.split_once('T')?;
    let mut date = date.split('-').map(str::parse::<i64>);
    let (y, m, d) = (date.next()?.ok()?, date.next()?.ok()?, date.next()?.ok()?);
    let mut time = time.split(':').map(str::parse::<i64>);
    let (h, min, s) = (time.next()?.ok()?, time.next()?.ok()?, time.next()?.ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || h > 23 || min > 59 || s > 60 {
        return None;
    }
    // Jours depuis 1970-01-01 (algorithme de H. Hinnant, calendrier grégorien proleptique).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let secs = u64::try_from(days * 86_400 + h * 3600 + min * 60 + s).ok()?;
    Some(UNIX_EPOCH + Duration::from_secs(secs))
}

/// Nombre d'instantanés locaux dans la sortie de `tmutil listlocalsnapshots /`
/// (« com.apple.TimeMachine.2026-10-25-101200.local »).
pub fn local_snapshots(tmutil: &str) -> usize {
    tmutil
        .lines()
        .filter(|l| l.trim_start().starts_with("com.apple.TimeMachine."))
        .count()
}

/// Un fichier qui n'existe qu'ici.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtRisk {
    pub path: PathBuf,
    pub modified: SystemTime,
    pub size: u64,
}

/// Ce qui serait perdu, dossier habituel par dossier habituel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Exposure {
    /// Fichiers à risque, du plus récemment modifié au plus ancien.
    pub files: Vec<AtRisk>,
    /// Dossiers habituels synchronisés avec iCloud : leurs fichiers n'y sont pas comptés.
    pub in_icloud: Vec<PathBuf>,
    /// Faux si la recherche a été arrêtée au bout du temps imparti.
    pub complete: bool,
}

/// Ce qui se retélécharge ou se réinstalle : pas compté comme une perte.
fn replaceable(path: &Path) -> bool {
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    matches!(
        extension.as_str(),
        "dmg"
            | "pkg"
            | "mpkg"
            | "iso"
            | "exe"
            | "msi"
            | "deb"
            | "crdownload"
            | "part"
            | "partial"
            | "download"
    )
}

/// Fichiers des dossiers `roots` qui ne sont ni dans un dossier synchronisé avec iCloud
/// (`in_icloud` le dit pour chaque dossier habituel), ni sauvegardés par Time Machine : modifiés
/// après `last_backup`, ou tous s'il n'y a pas de sauvegarde. Les installeurs et les
/// téléchargements inachevés ne comptent pas. Lecture seule.
pub fn exposure(
    roots: &[PathBuf],
    rules: &ForbiddenRules,
    last_backup: Option<SystemTime>,
    in_icloud: &dyn Fn(&Path) -> bool,
    deadline: Option<std::time::Instant>,
) -> Exposure {
    let mut out = Exposure {
        complete: true,
        ..Exposure::default()
    };
    for root in roots {
        if in_icloud(root) {
            out.in_icloud.push(root.clone());
            continue;
        }
        let Ok(report) = scan(root, rules, Depth::Recursive) else {
            continue;
        };
        for file in report.files {
            if deadline.is_some_and(|d| std::time::Instant::now() > d) {
                out.complete = false;
                break;
            }
            if replaceable(&file.path) {
                continue;
            }
            let Ok(modified) = std::fs::metadata(&file.path).and_then(|m| m.modified()) else {
                continue;
            };
            if last_backup.is_none_or(|backup| modified > backup) {
                out.files.push(AtRisk {
                    path: file.path,
                    modified,
                    size: file.identity.size,
                });
            }
        }
    }
    out.files.sort_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| a.path.cmp(&b.path))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_machine_destinations_are_read_from_tmutil() {
        let configured = "====================================================\n\
                          Name          : Sauvegarde\n\
                          Kind          : Local\n\
                          Mount Point   : /Volumes/Sauvegarde\n\
                          ID            : 6B7A2C10-0000\n";
        assert_eq!(destinations(configured), vec!["Sauvegarde".to_owned()]);
        assert!(destinations("tmutil: No destinations configured.").is_empty());
    }

    #[test]
    fn the_last_backup_is_the_latest_snapshot_date() {
        let xml = "<dict><key>Destinations</key><array><dict>\
                   <key>SnapshotDates</key><array>\
                   <date>2026-09-01T08:00:00Z</date>\
                   <date>2026-10-25T10:12:00Z</date>\
                   </array></dict></array></dict>";
        assert_eq!(last_snapshot(xml), parse_iso_utc("2026-10-25T10:12:00Z"));
        assert_eq!(
            last_snapshot("<dict><key>PreferencesVersion</key></dict>"),
            None
        );
    }

    #[test]
    fn local_snapshots_are_counted() {
        let out = "Snapshots for disk /:\ncom.apple.TimeMachine.2026-10-25-101200.local\n\
                   com.apple.TimeMachine.2026-10-25-111200.local\n";
        assert_eq!(local_snapshots(out), 2);
        assert_eq!(local_snapshots("Snapshots for disk /:\n"), 0);
    }

    #[test]
    fn iso_dates_are_converted_exactly() {
        assert_eq!(
            parse_iso_utc("1970-01-02T00:00:01Z"),
            Some(UNIX_EPOCH + Duration::from_secs(86_401))
        );
        assert_eq!(
            parse_iso_utc("2026-10-26T00:00:00Z"),
            Some(UNIX_EPOCH + Duration::from_secs(1_792_972_800))
        );
        assert_eq!(parse_iso_utc("2026-13-01T00:00:00Z"), None);
        assert_eq!(parse_iso_utc("hier"), None);
    }
}
