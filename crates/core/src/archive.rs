//! Archive .zip d'un dossier, écrite puis **relue** : l'original ne sera retiré (à la
//! corbeille) que si chaque fichier de l'archive est identique, octet pour octet, au fichier
//! d'origine, et s'il n'y a ni fichier en trop ni fichier manquant.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;

use std::time::{SystemTime, UNIX_EPOCH};

use walkdir::WalkDir;
use zip::DateTime;
use zip::ZipArchive;
use zip::write::{SimpleFileOptions, ZipWriter};

use crate::identity::FileIdentity;

/// Contenu d'une archive vérifiée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveSummary {
    pub files: usize,
    pub bytes: u64,
}

/// Pourquoi l'archivage n'a pas abouti.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArchiveError {
    /// Lien symbolique ou fichier spécial : l'archive ne le restituerait pas à l'identique.
    Unsupported(String),
    /// Nom non UTF-8 : impossible à noter fidèlement dans un .zip.
    NotUtf8(String),
    /// L'archive relue ne correspond pas au dossier.
    Mismatch(String),
    Io(String),
}

impl std::fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ArchiveError::Unsupported(path) => write!(f, "élément non archivable : {path}"),
            ArchiveError::NotUtf8(path) => write!(f, "nom non pris en charge : {path}"),
            ArchiveError::Mismatch(detail) => write!(f, "archive non conforme : {detail}"),
            ArchiveError::Io(message) => f.write_str(message),
        }
    }
}

impl From<io::Error> for ArchiveError {
    fn from(error: io::Error) -> Self {
        ArchiveError::Io(error.to_string())
    }
}

impl From<zip::result::ZipError> for ArchiveError {
    fn from(error: zip::result::ZipError) -> Self {
        ArchiveError::Io(error.to_string())
    }
}

/// Une entrée du dossier : chemin relatif (séparateur `/`), nature et, pour un fichier,
/// identité (pour détecter un changement pendant l'archivage).
#[derive(Debug, PartialEq, Eq)]
struct Entry {
    relative: String,
    is_dir: bool,
    identity: Option<FileIdentity>,
}

/// Liste le contenu de `folder`, ou refuse s'il contient ce qu'un .zip ne rend pas fidèlement.
fn list_entries(folder: &Path) -> Result<Vec<Entry>, ArchiveError> {
    let mut out = Vec::new();
    for entry in WalkDir::new(folder)
        .min_depth(1)
        .follow_links(false)
        .sort_by_file_name()
    {
        let entry = entry.map_err(|error| ArchiveError::Io(error.to_string()))?;
        let relative = entry
            .path()
            .strip_prefix(folder)
            .map_err(|_| ArchiveError::Io("chemin inattendu".into()))?;
        let display = relative.display().to_string();
        let parts: Option<Vec<&str>> = relative
            .components()
            .map(|c| c.as_os_str().to_str())
            .collect();
        let relative = parts
            .ok_or_else(|| ArchiveError::NotUtf8(display.clone()))?
            .join("/");
        let file_type = entry.file_type();
        if file_type.is_dir() {
            out.push(Entry {
                relative,
                is_dir: true,
                identity: None,
            });
        } else if file_type.is_file() {
            let meta = entry
                .metadata()
                .map_err(|error| ArchiveError::Io(error.to_string()))?;
            out.push(Entry {
                relative,
                is_dir: false,
                identity: Some(FileIdentity::of(&meta)),
            });
        } else {
            return Err(ArchiveError::Unsupported(display));
        }
    }
    Ok(out)
}

/// Vérifie qu'un dossier peut être archivé fidèlement, sans rien écrire.
pub fn check_archivable(folder: &Path) -> Result<(), ArchiveError> {
    list_entries(folder).map(|_| ())
}

/// Écrit l'archive de `folder` dans `out` (déjà créé, vide), la relit et la compare, puis
/// vérifie que le dossier n'a pas changé pendant l'opération.
pub fn write_and_verify(
    folder: &Path,
    out: File,
    archive_path: &Path,
) -> Result<ArchiveSummary, ArchiveError> {
    let entries = list_entries(folder)?;
    let mut writer = ZipWriter::new(out);
    for entry in &entries {
        let source = folder.join(&entry.relative);
        let options = options_for(&fs::symlink_metadata(&source)?);
        if entry.is_dir {
            writer.add_directory(format!("{}/", entry.relative), options)?;
        } else {
            writer.start_file(entry.relative.as_str(), options)?;
            io::copy(&mut File::open(&source)?, &mut writer)?;
        }
    }
    let mut file = writer.finish()?;
    file.flush()?;
    file.sync_all()?;
    sync_parent(archive_path)?;
    let summary = verify(folder, &entries, archive_path)?;
    // Un fichier ajouté, retiré ou modifié pendant l'archivage manquerait à l'archive.
    if list_entries(folder)? != entries {
        return Err(ArchiveError::Mismatch(
            "le dossier a changé pendant l'archivage".into(),
        ));
    }
    Ok(summary)
}

/// Options d'une entrée : compression, date de modification et permissions d'origine.
fn options_for(meta: &fs::Metadata) -> SimpleFileOptions {
    let mut options = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .large_file(true);
    if let Some(time) = meta.modified().ok().and_then(zip_time) {
        options = options.last_modified_time(time);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        options = options.unix_permissions(meta.permissions().mode() & 0o7777);
    }
    options
}

/// Date UTC au format .zip (résolution de 2 s, années 1980 à 2107) ; `None` hors limites.
fn zip_time(time: SystemTime) -> Option<DateTime> {
    let secs = time.duration_since(UNIX_EPOCH).ok()?.as_secs();
    let days = i64::try_from(secs / 86_400).ok()?;
    let rest = secs % 86_400;
    // Conversion jours → date civile (algorithme de H. Hinnant, domaine public).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    DateTime::from_date_and_time(
        u16::try_from(year).ok()?,
        u8::try_from(month).ok()?,
        u8::try_from(day).ok()?,
        u8::try_from(rest / 3600).ok()?,
        u8::try_from(rest % 3600 / 60).ok()?,
        u8::try_from(rest % 60).ok()?,
    )
    .ok()
}

/// Rend durable l'entrée de répertoire de l'archive (sous Unix ; ailleurs, sans objet).
fn sync_parent(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    if let Some(parent) = path.parent() {
        File::open(parent)?.sync_all()?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn verify(
    folder: &Path,
    entries: &[Entry],
    archive_path: &Path,
) -> Result<ArchiveSummary, ArchiveError> {
    let mut archive = ZipArchive::new(File::open(archive_path)?)?;
    let expected: BTreeSet<String> = entries
        .iter()
        .map(|e| {
            if e.is_dir {
                format!("{}/", e.relative)
            } else {
                e.relative.clone()
            }
        })
        .collect();
    let found: BTreeSet<String> = archive.file_names().map(str::to_owned).collect();
    if expected != found {
        return Err(ArchiveError::Mismatch(format!(
            "{} entrées attendues, {} trouvées",
            expected.len(),
            found.len()
        )));
    }
    let mut summary = ArchiveSummary { files: 0, bytes: 0 };
    for entry in entries.iter().filter(|e| !e.is_dir) {
        let original = folder.join(&entry.relative);
        let mut packed = archive.by_name(&entry.relative)?;
        // La lecture complète vérifie aussi le CRC de l'entrée.
        if !same_stream(&mut File::open(&original)?, &mut packed)? {
            return Err(ArchiveError::Mismatch(format!(
                "contenu différent : {}",
                entry.relative
            )));
        }
        summary.files += 1;
        summary.bytes += fs::metadata(&original)?.len();
    }
    Ok(summary)
}

fn same_stream(a: &mut impl Read, b: &mut impl Read) -> io::Result<bool> {
    let (mut ba, mut bb) = (vec![0u8; 64 * 1024], vec![0u8; 64 * 1024]);
    loop {
        let na = read_full(a, &mut ba)?;
        let nb = read_full(b, &mut bb)?;
        if na != nb || ba[..na] != bb[..nb] {
            return Ok(false);
        }
        if na == 0 {
            return Ok(true);
        }
    }
}

/// Lit jusqu'à remplir `buf` ou atteindre la fin (un flux compressé rend des morceaux).
fn read_full(reader: &mut impl Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..])? {
            0 => break,
            n => filled += n,
        }
    }
    Ok(filled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zip_dates_are_civil_utc_dates() {
        // 1 791 491 070 s = 2026-10-08 20:24:30 UTC (22:24 à Paris).
        let time = UNIX_EPOCH + std::time::Duration::from_secs(1_791_491_070);
        let date = zip_time(time);
        assert_eq!(
            date.map(|d| (d.year(), d.month(), d.day(), d.hour(), d.minute())),
            Some((2026, 10, 8, 20, 24))
        );
        // Avant 1980 : hors du format .zip, pas de date plutôt qu'une date fausse.
        assert!(zip_time(UNIX_EPOCH).is_none());
    }
}
