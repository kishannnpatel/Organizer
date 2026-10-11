//! Import depuis une carte mémoire (SPEC-photo §2.2, PLAN §10.4 P3).
//!
//! - La carte est **lue seulement** : rien n'y est écrit, déplacé ni supprimé.
//! - Chaque fichier est copié par [`exec::copy_verified`] : copie relue, empreinte BLAKE3
//!   comparée à celle de la source, jamais d'écrasement.
//! - Les fichiers déjà importés sont reconnus (index chiffré dans le coffre, et fichier
//!   identique déjà présent à la destination) et ignorés.
//! - Destination : `<dossier>/AAAA/AAAA-MM-JJ <séance>/RAW|JPEG|Vidéos/`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use crate::exec::{self, Copied, civil_date};
use crate::forbidden::ForbiddenRules;

/// Genre de fichier, qui décide du sous-dossier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Kind {
    Raw,
    Image,
    Video,
}

impl Kind {
    /// Sous-dossier de la séance.
    pub fn folder(self) -> &'static str {
        match self {
            Self::Raw => "RAW",
            Self::Image => "JPEG",
            Self::Video => "Vidéos",
        }
    }
}

const RAW: &[&str] = &[
    "arw", "srf", "sr2", "cr3", "cr2", "crw", "nef", "nrw", "dng", "raf", "orf", "rw2", "pef",
    "srw", "3fr", "iiq", "x3f", "rwl",
];
const IMAGE: &[&str] = &["jpg", "jpeg", "heic", "heif", "hif", "tif", "tiff"];
const VIDEO: &[&str] = &["mp4", "mov", "mts", "m2ts", "avi", "mxf", "3gp", "m4v"];

/// Genre d'un fichier d'après son extension ; `None` : pas une photo ni une vidéo.
pub fn kind_of(path: &Path) -> Option<Kind> {
    let extension = path.extension()?.to_string_lossy().to_lowercase();
    if RAW.contains(&extension.as_str()) {
        Some(Kind::Raw)
    } else if IMAGE.contains(&extension.as_str()) {
        Some(Kind::Image)
    } else if VIDEO.contains(&extension.as_str()) {
        Some(Kind::Video)
    } else {
        None
    }
}

/// Une carte (ou un disque) qui ressemble à celle d'un appareil photo : elle a un `DCIM`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Card {
    pub root: PathBuf,
    pub name: String,
}

/// Cartes montées dans `volumes` (`/Volumes` sur macOS) : dossiers réels (pas les liens,
/// comme « Macintosh HD ») qui contiennent `DCIM` (norme DCF des appareils photo).
pub fn find_cards(volumes: &Path) -> Vec<Card> {
    let Ok(entries) = std::fs::read_dir(volumes) else {
        return Vec::new();
    };
    let mut cards: Vec<Card> = entries
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| e.path().join("DCIM").is_dir())
        .map(|e| Card {
            root: e.path(),
            name: e.file_name().to_string_lossy().into_owned(),
        })
        .collect();
    cards.sort_by(|a, b| a.name.cmp(&b.name));
    cards
}

/// Un fichier de la carte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    pub path: PathBuf,
    pub kind: Kind,
    pub size: u64,
    /// Date de modification (Unix), mise par l'appareil à la prise de vue.
    pub modified: u64,
}

impl SourceFile {
    fn quick_key(&self) -> String {
        let name = self.path.file_name().unwrap_or_default().to_string_lossy();
        format!("{name}|{}|{}", self.size, self.modified)
    }
}

/// Photos et vidéos de la carte (tous les dossiers : `DCIM`, et `PRIVATE/M4ROOT/CLIP` où les
/// Sony rangent les vidéos), sans les fichiers et dossiers cachés (`.Trashes`, `._…`).
pub fn list_media(card: &Path) -> Vec<SourceFile> {
    let mut files: Vec<SourceFile> = walkdir::WalkDir::new(card)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !e.file_name().to_string_lossy().starts_with('.'))
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| {
            let kind = kind_of(e.path())?;
            let meta = e.metadata().ok()?;
            let modified = meta
                .modified()
                .ok()?
                .duration_since(UNIX_EPOCH)
                .ok()?
                .as_secs();
            Some(SourceFile {
                path: e.into_path(),
                kind,
                size: meta.len(),
                modified,
            })
        })
        .collect();
    files.sort_by(|a, b| (a.modified, &a.path).cmp(&(b.modified, &b.path)));
    files
}

/// Ce qui a déjà été importé : chiffré dans le coffre (les noms et empreintes de tes photos
/// ne sont pas lisibles sans le mot de passe).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportIndex {
    /// « nom|taille|date » → empreinte : reconnaît un fichier sans le relire.
    quick: BTreeMap<String, String>,
    /// empreinte → chemin de la copie.
    hashes: BTreeMap<String, PathBuf>,
}

impl ImportIndex {
    fn knows(&self, file: &SourceFile) -> bool {
        self.quick.contains_key(&file.quick_key())
    }

    fn remember(&mut self, file: &SourceFile, hash: &str, copy: &Path) {
        self.quick.insert(file.quick_key(), hash.to_owned());
        self.hashes.insert(hash.to_owned(), copy.to_path_buf());
    }

    /// Nombre de fichiers connus.
    pub fn len(&self) -> usize {
        self.hashes.len()
    }

    /// Vrai si rien n'a encore été importé.
    pub fn is_empty(&self) -> bool {
        self.hashes.is_empty()
    }
}

/// Nom de séance utilisable comme nom de dossier (séparateurs et caractères de contrôle
/// retirés, 80 caractères au plus) ; « Séance » s'il est vide.
pub fn session_folder_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '/' | '\\' | ':'))
        .take(80)
        .collect();
    let cleaned = cleaned.trim().trim_start_matches('.').trim();
    if cleaned.is_empty() {
        "Séance".to_owned()
    } else {
        cleaned.to_owned()
    }
}

/// Un fichier prévu dans l'import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    pub source: SourceFile,
    /// Dossier de destination (jour de la prise de vue, séance, genre).
    pub dest_dir: PathBuf,
    /// Déjà importé lors d'un import précédent : ignoré.
    pub already: bool,
}

/// L'aperçu d'un import, avant toute copie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportPlan {
    pub files: Vec<Planned>,
}

impl ImportPlan {
    /// Fichiers à copier.
    pub fn to_copy(&self) -> impl Iterator<Item = &Planned> {
        self.files.iter().filter(|f| !f.already)
    }

    /// Dossiers de séance qui recevront des fichiers.
    pub fn folders(&self) -> Vec<PathBuf> {
        let mut folders: Vec<PathBuf> = self
            .to_copy()
            .filter_map(|f| f.dest_dir.parent().map(Path::to_path_buf))
            .collect();
        folders.sort();
        folders.dedup();
        folders
    }
}

/// Prépare l'import de `card` vers `dest_root` : un dossier par jour de prise de vue (date
/// locale : `utc_offset_secs` est le décalage du fuseau de l'utilisateur), nommé avec la séance.
pub fn plan(
    card: &Path,
    dest_root: &Path,
    session: &str,
    utc_offset_secs: i64,
    index: &ImportIndex,
) -> ImportPlan {
    let session = session_folder_name(session);
    let files = list_media(card)
        .into_iter()
        .map(|source| {
            let local = source.modified.saturating_add_signed(utc_offset_secs);
            let day = civil_date(local);
            let dest_dir = dest_root
                .join(&day[..4])
                .join(format!("{day} {session}"))
                .join(source.kind.folder());
            Planned {
                already: index.knows(&source),
                source,
                dest_dir,
            }
        })
        .collect();
    ImportPlan { files }
}

/// Bilan d'un import.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportReport {
    /// Copiés et vérifiés (empreinte relue identique).
    pub copied: usize,
    pub bytes: u64,
    /// Déjà importés (index, ou fichier identique déjà à la destination) : ignorés.
    pub already: usize,
    pub errors: Vec<(PathBuf, String)>,
}

/// Copie les fichiers prévus. `progress(fait, total)` est appelé après chaque fichier.
pub fn run(
    plan: &ImportPlan,
    index: &mut ImportIndex,
    rules: &ForbiddenRules,
    mut progress: impl FnMut(usize, usize),
) -> ImportReport {
    let mut report = ImportReport {
        already: plan.files.iter().filter(|f| f.already).count(),
        ..ImportReport::default()
    };
    let total = plan.to_copy().count();
    for (done, planned) in plan.to_copy().enumerate() {
        let source = &planned.source;
        let outcome = exec::file_hash(&source.path)
            .map_err(|e| e.to_string())
            .and_then(|hash| {
                if index.hashes.contains_key(&hash) {
                    // Même contenu déjà importé sous un autre nom ou depuis une autre carte.
                    index.quick.insert(source.quick_key(), hash);
                    return Ok(None);
                }
                let name = source
                    .path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let copied =
                    exec::copy_verified(&source.path, &planned.dest_dir, &name, &hash, rules)
                        .map_err(|e| e.to_string())?;
                Ok(Some((hash, copied)))
            });
        match outcome {
            Ok(None) => report.already += 1,
            Ok(Some((hash, Copied::New { path, bytes }))) => {
                index.remember(source, &hash, &path);
                report.copied += 1;
                report.bytes += bytes;
            }
            Ok(Some((hash, Copied::AlreadyThere { path }))) => {
                index.remember(source, &hash, &path);
                report.already += 1;
            }
            Err(error) => report.errors.push((source.path.clone(), error)),
        }
        progress(done + 1, total);
    }
    report
}
