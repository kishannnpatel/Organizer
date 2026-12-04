//! Analyses en lecture seule d'un dossier : dossiers oubliés, doublons, documents
//! sensibles, espace disque, recherche. Aucune ne modifie le disque ; leurs propositions
//! passent ensuite par `policy::review` puis `exec::execute`, comme le rangement.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::hash::{DefaultHasher, Hasher};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::forbidden::ForbiddenRules;
use crate::identity::FileIdentity;
use crate::policy::{fold, protected_category, protected_folder};
use crate::scan::{Depth, ScanError, SkipReason, content_rule, scan};

/// D'où vient la date de « dernière utilisation » affichée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateSource {
    /// Date de dernier accès, plus récente que la modification : le système l'a notée.
    LastAccess,
    /// Repli sur la date de modification (dernier accès absent ou non mis à jour).
    Modification,
}

/// Un sous-dossier dont rien n'a été utilisé depuis le seuil.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForgottenFolder {
    pub path: PathBuf,
    pub last_used: SystemTime,
    pub source: DateSource,
    pub files: usize,
    pub bytes: u64,
    /// Contient des photos, papiers, code ou sauvegardes : à archiver, jamais à jeter.
    pub protected: bool,
}

/// Sous-dossiers directs de `root` dont **rien à l'intérieur** n'a servi depuis `threshold`.
/// La date de création ne compte jamais (SPEC §3.5).
pub fn forgotten_folders(
    root: &Path,
    rules: &ForbiddenRules,
    threshold: Duration,
    now: SystemTime,
) -> Result<Vec<ForgottenFolder>, ScanError> {
    let report = scan(root, rules, Depth::TopLevel)?;
    let mut out = Vec::new();
    let entries = fs::read_dir(&report.root).map_err(|e| ScanError::RootUnreadable {
        root: report.root.clone(),
        message: e.to_string(),
    })?;
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.is_dir()
            || rules.check(&path.to_string_lossy()).is_some()
            || content_rule(&path, rules.platform())
                .ok()
                .flatten()
                .is_some()
        {
            continue;
        }
        let Ok(inner) = scan(&path, rules, Depth::Recursive) else {
            continue;
        };
        // Un dossier contenant une zone interdite (dépôt, paquet…) n'est jamais proposé.
        if inner.skipped.iter().any(|s| {
            matches!(
                s.reason,
                SkipReason::Forbidden(_) | SkipReason::Unreadable(_)
            ) && fs::symlink_metadata(&s.path).is_ok_and(|m| m.is_dir())
        }) {
            continue;
        }
        let bytes = inner
            .files
            .iter()
            .fold(0u64, |sum, f| sum.saturating_add(f.identity.size));
        let protected = protected_folder(&path).is_some()
            || inner
                .files
                .iter()
                .any(|f| protected_category(&f.path).is_some());
        let Some((last, source)) = last_use(inner.files.iter().map(|f| f.path.as_path())) else {
            continue;
        };
        if now.duration_since(last).unwrap_or(Duration::ZERO) >= threshold {
            out.push(ForgottenFolder {
                path,
                last_used: last,
                source,
                files: inner.files.len(),
                bytes,
                protected,
            });
        }
    }
    out.sort_by_key(|f| std::cmp::Reverse(f.bytes));
    Ok(out)
}

/// Dernière utilisation d'un ensemble de fichiers : la date d'accès quand le système l'a
/// notée (plus récente que la modification), sinon la date de modification.
fn last_use<'a>(files: impl Iterator<Item = &'a Path>) -> Option<(SystemTime, DateSource)> {
    let mut last_used: Option<(SystemTime, DateSource)> = None;
    for file in files {
        let Ok(meta) = fs::metadata(file) else {
            continue;
        };
        let candidate = match (meta.accessed().ok(), meta.modified().ok()) {
            (Some(a), Some(m)) if a > m => Some((a, DateSource::LastAccess)),
            (_, Some(m)) => Some((m, DateSource::Modification)),
            (Some(a), None) => Some((a, DateSource::LastAccess)),
            (None, None) => None,
        };
        if let Some((time, source)) = candidate
            && last_used.is_none_or(|(t, _)| time > t)
        {
            last_used = Some((time, source));
        }
    }
    last_used
}

/// Ce qu'est un vieil élément des téléchargements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadKind {
    /// Image disque ou paquet d'installation (.dmg, .pkg, .exe…) : en général déjà installé.
    Installer,
    /// Archive (.zip, .rar, .7z…) : en général déjà décompressée.
    Archive,
    /// Téléchargement jamais terminé (.crdownload, .part…).
    Unfinished,
    /// Dossier (souvent une archive décompressée).
    Folder,
    Other,
}

impl DownloadKind {
    fn of(path: &Path, is_dir: bool) -> Self {
        let extension = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        match extension.as_str() {
            "crdownload" | "part" | "partial" | "download" | "opdownload" => {
                DownloadKind::Unfinished
            }
            _ if is_dir => DownloadKind::Folder,
            "dmg" | "pkg" | "mpkg" | "iso" | "exe" | "msi" | "deb" | "rpm" | "appimage" => {
                DownloadKind::Installer
            }
            "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" => {
                DownloadKind::Archive
            }
            _ => DownloadKind::Other,
        }
    }
}

/// Un élément des téléchargements dont rien n'a servi depuis le seuil.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OldDownload {
    pub path: PathBuf,
    pub kind: DownloadKind,
    pub bytes: u64,
    pub last_used: SystemTime,
    pub source: DateSource,
}

/// Éléments posés directement dans `downloads` (fichiers et dossiers) dont rien n'a servi
/// depuis `threshold` : installeurs déjà passés, archives déjà ouvertes, téléchargements
/// jamais terminés… Du plus gros au plus petit. Lecture seule ; ce qui est caché, interdit
/// (application, dépôt git…) ou contient une zone interdite n'est jamais proposé.
pub fn old_downloads(
    downloads: &Path,
    rules: &ForbiddenRules,
    threshold: Duration,
    now: SystemTime,
) -> Result<Vec<OldDownload>, ScanError> {
    let report = scan(downloads, rules, Depth::TopLevel)?;
    let entries = fs::read_dir(&report.root).map_err(|e| ScanError::RootUnreadable {
        root: report.root.clone(),
        message: e.to_string(),
    })?;
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !(meta.is_file() || meta.is_dir())
            || rules.check(&path.to_string_lossy()).is_some()
            || content_rule(&path, rules.platform())
                .ok()
                .flatten()
                .is_some()
        {
            continue;
        }
        let (bytes, last) = if meta.is_dir() {
            let Ok(inner) = scan(&path, rules, Depth::Recursive) else {
                continue;
            };
            if inner.skipped.iter().any(|s| {
                matches!(
                    s.reason,
                    SkipReason::Forbidden(_) | SkipReason::Unreadable(_)
                ) && fs::symlink_metadata(&s.path).is_ok_and(|m| m.is_dir())
            }) {
                continue;
            }
            let bytes = inner
                .files
                .iter()
                .fold(0u64, |sum, f| sum.saturating_add(f.identity.size));
            // Un dossier vide a l'âge du dossier lui-même.
            let last = last_use(inner.files.iter().map(|f| f.path.as_path()))
                .or_else(|| last_use(std::iter::once(path.as_path())));
            (bytes, last)
        } else {
            (meta.len(), last_use(std::iter::once(path.as_path())))
        };
        let Some((last_used, source)) = last else {
            continue;
        };
        if now.duration_since(last_used).unwrap_or(Duration::ZERO) >= threshold {
            out.push(OldDownload {
                kind: DownloadKind::of(&path, meta.is_dir()),
                path,
                bytes,
                last_used,
                source,
            });
        }
    }
    out.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
    Ok(out)
}

/// Un groupe de fichiers au contenu strictement identique (comparé octet par octet).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateGroup {
    /// Le plus ancien : celui qu'on garde.
    pub keep: PathBuf,
    pub copies: Vec<(PathBuf, FileIdentity)>,
    pub size: u64,
}

/// Doublons exacts sous `root` (sous-dossiers compris, zones interdites exclues).
pub fn duplicates(root: &Path, rules: &ForbiddenRules) -> Result<Vec<DuplicateGroup>, ScanError> {
    let report = scan(root, rules, Depth::Recursive)?;
    Ok(group_duplicates(report.files, None).0)
}

/// Les dossiers habituels de l'utilisateur, là où les suggestions de ménage sont cherchées
/// sans qu'il ait à choisir : Bureau, Documents, Téléchargements, Images, Vidéos, Musique.
pub fn usual_folders(home: &Path) -> Vec<PathBuf> {
    [
        "Desktop",
        "Bureau",
        "Documents",
        "Downloads",
        "Téléchargements",
        "Pictures",
        "Images",
        "Movies",
        "Vidéos",
        "Music",
        "Musique",
    ]
    .iter()
    .map(|name| home.join(name))
    .filter(|path| path.is_dir())
    .collect()
}

/// Les dossiers principaux du compte, sous `home` : les dossiers habituels, plus Public et
/// sa « Drop Box » (partage de fichiers, créés par macOS), Applications et Sites. Jamais
/// proposés à la corbeille ni en archive, même vides.
pub fn account_folders(home: &Path) -> Vec<PathBuf> {
    let mut folders = usual_folders(home);
    folders.extend(
        ["Public", "Public/Drop Box", "Applications", "Sites"]
            .iter()
            .map(|name| home.join(name))
            .filter(|path| path.is_dir()),
    );
    folders
}

/// Fichiers candidats de plusieurs dossiers ; un dossier illisible est simplement sauté, un
/// fichier resté dans le cloud n'est jamais lu (le lire le téléchargerait).
pub fn local_files(
    roots: &[PathBuf],
    rules: &ForbiddenRules,
    cloud: &dyn crate::cloud::CloudSync,
) -> Vec<crate::scan::FileEntry> {
    let mut files: Vec<crate::scan::FileEntry> = roots
        .iter()
        .filter_map(|root| scan(root, rules, Depth::Recursive).ok())
        .flat_map(|report| report.files)
        .filter(|f| cloud.state(&f.path) == crate::cloud::CloudState::Local)
        .filter(|f| !crate::kits::inside_a_built_kit(&f.path))
        .collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files.dedup_by(|a, b| a.path == b.path);
    files
}

/// Doublons exacts dans plusieurs dossiers (une copie du Bureau et l'original des
/// Téléchargements sont trouvés ensemble). `true` si la recherche est allée au bout.
pub fn duplicates_in(
    roots: &[PathBuf],
    rules: &ForbiddenRules,
    cloud: &dyn crate::cloud::CloudSync,
    deadline: Option<std::time::Instant>,
) -> (Vec<DuplicateGroup>, bool) {
    group_duplicates(local_files(roots, rules, cloud), deadline)
}

/// Taille du début de fichier comparé en premier : deux fichiers de même taille au début
/// différent (deux vidéos d'un même appareil…) sont écartés sans être lus en entier.
const PREFIX: usize = 64 * 1024;

type Candidate = (PathBuf, FileIdentity);

/// Regroupe `groups` selon une empreinte calculée en parallèle ; seuls les sous-groupes d'au
/// moins deux fichiers restent. Un fichier illisible est écarté. `false` si l'heure limite
/// est passée avant la fin.
fn split_by(
    groups: Vec<(u64, Vec<Candidate>)>,
    deadline: Option<std::time::Instant>,
    key: impl Fn(&Path, u64) -> io::Result<u64> + Sync,
) -> (Vec<(u64, Vec<Candidate>)>, bool) {
    let flat: Vec<(usize, &Candidate)> = groups
        .iter()
        .enumerate()
        .flat_map(|(g, (_, files))| files.iter().map(move |f| (g, f)))
        .collect();
    let stop = crate::parallel::Stop {
        deadline,
        limit: None,
    };
    let (keys, complete) = crate::parallel::map(&flat, stop, |(_, (path, identity))| {
        key(path, identity.size).ok()
    });
    let mut by_key: HashMap<(usize, u64), Vec<Candidate>> = HashMap::new();
    for ((g, file), k) in flat.iter().zip(keys) {
        if let Some(k) = k {
            by_key.entry((*g, k)).or_default().push((*file).clone());
        }
    }
    let mut out: Vec<(u64, Vec<Candidate>)> = by_key
        .into_iter()
        .filter(|(_, same)| same.len() > 1)
        .map(|((g, _), same)| (groups[g].0, same))
        .collect();
    out.sort_by(|a, b| (a.0, &a.1[0].0).cmp(&(b.0, &b.1[0].0)));
    (out, complete)
}

fn group_duplicates(
    files: Vec<crate::scan::FileEntry>,
    deadline: Option<std::time::Instant>,
) -> (Vec<DuplicateGroup>, bool) {
    let late = || deadline.is_some_and(|d| std::time::Instant::now() > d);
    let mut by_size: HashMap<u64, Vec<Candidate>> = HashMap::new();
    for file in files.into_iter().filter(|f| f.identity.size > 0) {
        by_size
            .entry(file.identity.size)
            .or_default()
            .push((file.path, file.identity));
    }
    let same_size: Vec<(u64, Vec<Candidate>)> =
        by_size.into_iter().filter(|(_, c)| c.len() > 1).collect();
    // 1. Le début du fichier (le fichier entier s'il est petit).
    let (same_start, mut complete) = split_by(same_size, deadline, |path, size| {
        prefix_hash(path, size.min(PREFIX as u64) as usize)
    });
    // 2. Le contenu entier, seulement pour les gros fichiers en groupe de trois ou plus : un
    //    groupe de deux est comparé directement (une lecture de chacun au lieu de deux).
    let (small, big): (Vec<_>, Vec<_>) = same_start
        .into_iter()
        .partition(|(size, files)| *size <= PREFIX as u64 || files.len() == 2);
    let (big, complete_big) = if late() {
        (Vec::new(), big.is_empty())
    } else {
        split_by(big, deadline, |path, _| content_hash(path))
    };
    complete &= complete_big;
    // 3. L'égalité est prouvée octet par octet, jamais déduite d'une empreinte.
    let mut candidates: Vec<(u64, Candidate, Vec<Candidate>)> = small
        .into_iter()
        .chain(big)
        .map(|(size, mut same)| {
            same.sort_by_key(|(path, identity)| (identity.modified, path.clone()));
            let keep = same.remove(0);
            (size, keep, same)
        })
        .collect();
    candidates.sort_by(|a, b| (a.0, &a.1.0).cmp(&(b.0, &b.1.0)));
    let pairs: Vec<(usize, &Candidate)> = candidates
        .iter()
        .enumerate()
        .flat_map(|(g, (_, _, copies))| copies.iter().map(move |c| (g, c)))
        .collect();
    let stop = crate::parallel::Stop {
        deadline,
        limit: None,
    };
    let (equal, complete_bytes) = crate::parallel::map(&pairs, stop, |(g, (path, _))| {
        same_bytes(&candidates[*g].1.0, path)
            .ok()
            .filter(|same| *same)
    });
    complete &= complete_bytes;
    let mut copies: Vec<Vec<Candidate>> = vec![Vec::new(); candidates.len()];
    for ((g, copy), same) in pairs.iter().zip(equal) {
        if same.is_some() {
            copies[*g].push((*copy).clone());
        }
    }
    let mut groups: Vec<DuplicateGroup> = candidates
        .iter()
        .zip(copies)
        .filter(|(_, copies)| !copies.is_empty())
        .map(|((size, (keep, _), _), copies)| DuplicateGroup {
            keep: keep.clone(),
            copies,
            size: *size,
        })
        .collect();
    groups.sort_by(|a, b| {
        (std::cmp::Reverse(a.size * a.copies.len() as u64), &a.keep)
            .cmp(&(std::cmp::Reverse(b.size * b.copies.len() as u64), &b.keep))
    });
    (groups, complete)
}

/// Empreinte des `limit` premiers octets (la taille connue évite un tampon trop grand).
fn prefix_hash(path: &Path, limit: usize) -> io::Result<u64> {
    let mut hasher = DefaultHasher::new();
    let mut buf = vec![0u8; limit];
    let mut file = File::open(path)?;
    let mut filled = 0;
    while filled < limit {
        let n = file.read(&mut buf[filled..])?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    hasher.write(&buf[..filled]);
    Ok(hasher.finish())
}

fn content_hash(path: &Path) -> io::Result<u64> {
    let mut hasher = DefaultHasher::new();
    let mut file = File::open(path)?;
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            return Ok(hasher.finish());
        }
        hasher.write(&buf[..n]);
    }
}

/// Contenu identique octet par octet ?
pub(crate) fn same_bytes(a: &Path, b: &Path) -> io::Result<bool> {
    let (mut fa, mut fb) = (File::open(a)?, File::open(b)?);
    let (mut ba, mut bb) = (vec![0u8; 64 * 1024], vec![0u8; 64 * 1024]);
    loop {
        let na = fa.read(&mut ba)?;
        let mut nb = 0;
        while nb < na {
            let n = fb.read(&mut bb[nb..na])?;
            if n == 0 {
                break;
            }
            nb += n;
        }
        if na != nb || ba[..na] != bb[..nb] {
            return Ok(false);
        }
        if na == 0 {
            return Ok(fb.read(&mut bb[..1])? == 0);
        }
    }
}

/// Plusieurs versions d'un même fichier, au contenu différent : on garde la plus récente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionGroup {
    /// La version la plus récente (date de modification).
    pub newest: PathBuf,
    /// Les autres, de la plus récente à la plus ancienne.
    pub older: Vec<(PathBuf, FileIdentity)>,
}

/// Nom de base d'un fichier sans ses marques de copie, et s'il en portait une :
/// « rapport (2) » → (« rapport », vrai), « Copie de rapport » et « rapport - copie 3 » aussi.
/// Un simple numéro (« cours 2 ») n'est pas une marque : ce sont souvent des fichiers
/// différents (chapitres, épisodes).
pub fn version_base(stem: &str) -> (String, bool) {
    let mut name = fold(stem).trim().to_owned();
    let mut marked = false;
    loop {
        let before = name.clone();
        for prefix in ["copie de ", "copy of "] {
            if let Some(rest) = name.strip_prefix(prefix) {
                name = rest.trim().to_owned();
            }
        }
        // « (2) » à la fin.
        if name.ends_with(')')
            && let Some(open) = name.rfind('(')
            && name[open + 1..name.len() - 1]
                .chars()
                .all(|c| c.is_ascii_digit())
            && open > 0
            && open + 2 < name.len()
        {
            name = name[..open].trim_end().to_owned();
        }
        // « copie », « copy », « copie 2 », précédés d'un espace, d'un tiret ou d'un « _ ».
        let without_number = name
            .trim_end_matches(|c: char| c.is_ascii_digit())
            .trim_end()
            .to_owned();
        for mark in ["copie", "copy"] {
            if let Some(rest) = without_number.strip_suffix(mark)
                && rest.ends_with([' ', '-'])
            {
                name = rest.trim_end_matches([' ', '-']).to_owned();
            }
        }
        if name == before {
            break;
        }
        marked = true;
    }
    (name, marked)
}

/// Versions d'un même fichier dans plusieurs dossiers : même dossier, même extension, et des
/// noms qui ne diffèrent que par une marque de copie (« facture (1).pdf », « facture -
/// copie.pdf »), au contenu différent (une copie identique est un doublon exact, proposé à
/// part). Un fichier resté dans le cloud n'est jamais lu. `true` si la recherche est allée
/// au bout.
pub fn versions_in(
    roots: &[PathBuf],
    rules: &ForbiddenRules,
    cloud: &dyn crate::cloud::CloudSync,
    deadline: Option<std::time::Instant>,
) -> (Vec<VersionGroup>, bool) {
    // Clé : (dossier, nom de base replié, extension) ; valeur : (chemin, identité, marqué).
    type Key = (PathBuf, String, String);
    let mut by_base: BTreeMap<Key, Vec<(PathBuf, FileIdentity, bool)>> = BTreeMap::new();
    for file in local_files(roots, rules, cloud) {
        let (Some(parent), Some(stem)) = (file.path.parent(), file.path.file_stem()) else {
            continue;
        };
        let extension = file
            .path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let (base, marked) = version_base(&stem.to_string_lossy());
        if base.is_empty() {
            continue;
        }
        by_base
            .entry((parent.to_path_buf(), base, extension))
            .or_default()
            .push((file.path, file.identity, marked));
    }
    let late = || deadline.is_some_and(|d| std::time::Instant::now() > d);
    let mut complete = true;
    let mut groups = Vec::new();
    for (_, mut members) in by_base {
        if members.len() < 2 || !members.iter().any(|(_, _, marked)| *marked) {
            continue;
        }
        if late() {
            complete = false;
            break;
        }
        // Plus récente d'abord ; une copie identique à une version déjà gardée est un
        // doublon exact, pas une version : elle est écartée ici.
        members.sort_by(|a, b| b.1.modified.cmp(&a.1.modified).then_with(|| a.0.cmp(&b.0)));
        let mut distinct: Vec<(PathBuf, FileIdentity)> = Vec::new();
        for (path, identity, _) in members {
            let duplicate = distinct.iter().any(|(kept, kept_identity)| {
                kept_identity.size == identity.size && same_bytes(kept, &path).unwrap_or(true)
            });
            if !duplicate {
                distinct.push((path, identity));
            }
        }
        if distinct.len() < 2 {
            continue;
        }
        let (newest, _) = distinct.remove(0);
        groups.push(VersionGroup {
            newest,
            older: distinct,
        });
    }
    (groups, complete)
}

/// Fichiers restés dans le cloud (« à la demande », sans données sur ce Mac) sous `roots`,
/// avec leur taille. Seules les métadonnées sont consultées : rien n'est lu ni téléchargé. Les
/// éléments cachés sont ignorés ; un paquet (document Pages, bibliothèque…) compte pour un.
pub fn cloud_only(
    roots: &[PathBuf],
    cloud: &dyn crate::cloud::CloudSync,
    deadline: Option<std::time::Instant>,
) -> (Vec<(PathBuf, u64)>, bool) {
    let not_here = |path: &Path| cloud.state(path) == crate::cloud::CloudState::NotDownloaded;
    let mut out = Vec::new();
    let mut complete = true;
    for root in roots {
        let mut walker = walkdir::WalkDir::new(root)
            .follow_links(false)
            .min_depth(1)
            .into_iter();
        while let Some(entry) = walker.next() {
            if deadline.is_some_and(|d| std::time::Instant::now() > d) {
                complete = false;
                break;
            }
            let Ok(entry) = entry else {
                continue;
            };
            if entry.file_name().to_string_lossy().starts_with('.') {
                if entry.file_type().is_dir() {
                    walker.skip_current_dir();
                }
                continue;
            }
            let path = entry.path();
            let package = entry.file_type().is_dir()
                && path
                    .extension()
                    .and_then(|e| {
                        crate::forbidden::package_reason(&e.to_string_lossy().to_lowercase())
                    })
                    .is_some();
            if package {
                walker.skip_current_dir();
            } else if !entry.file_type().is_file() {
                continue;
            }
            if not_here(path) {
                let size = entry.metadata().map_or(0, |m| m.len());
                out.push((path.to_path_buf(), size));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    (out, complete)
}

/// Une séance de travail : des fichiers modifiés les uns à la suite des autres, sans pause
/// plus longue que l'écart choisi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkSession {
    pub start: SystemTime,
    pub end: SystemTime,
    /// Du plus récemment modifié au plus ancien.
    pub files: Vec<(PathBuf, SystemTime)>,
}

/// Séances de travail retrouvées d'après les dates de modification des fichiers des dossiers
/// donnés, depuis `since` : deux modifications séparées de plus de `gap` ouvrent une nouvelle
/// séance. La plus récente d'abord. Lecture seule ; ni fichier caché ni zone interdite. Une
/// date de modification dans le futur est ignorée. `true` si la recherche est allée au bout.
pub fn work_sessions(
    roots: &[PathBuf],
    rules: &ForbiddenRules,
    since: SystemTime,
    now: SystemTime,
    gap: Duration,
    deadline: Option<std::time::Instant>,
) -> (Vec<WorkSession>, bool) {
    let mut touched: Vec<(PathBuf, SystemTime)> = Vec::new();
    let mut complete = true;
    for root in roots {
        let Ok(report) = scan(root, rules, Depth::Recursive) else {
            continue;
        };
        for file in report.files {
            if deadline.is_some_and(|d| std::time::Instant::now() > d) {
                complete = false;
                break;
            }
            if let Ok(modified) = fs::metadata(&file.path).and_then(|m| m.modified())
                && modified >= since
                && modified <= now
            {
                touched.push((file.path, modified));
            }
        }
    }
    touched.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
    touched.dedup_by(|a, b| a.0 == b.0);
    let mut sessions: Vec<WorkSession> = Vec::new();
    for (path, modified) in touched {
        match sessions.last_mut() {
            Some(session)
                if modified
                    .duration_since(session.end)
                    .unwrap_or(Duration::ZERO)
                    <= gap =>
            {
                session.end = modified;
                session.files.push((path, modified));
            }
            _ => sessions.push(WorkSession {
                start: modified,
                end: modified,
                files: vec![(path, modified)],
            }),
        }
    }
    for session in &mut sessions {
        session.files.reverse();
    }
    sessions.reverse();
    (sessions, complete)
}

/// Ce qui rend un document sensible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sensitive {
    Iban,
    CardNumber,
    Secret,
    /// Deviné d'après le nom du fichier : RIB, pièce d'identité, impôts, fiche de paie…
    Named(&'static str),
}

/// Un document sensible qui traîne, et pourquoi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SensitiveFile {
    pub path: PathBuf,
    pub identity: FileIdentity,
    pub kind: Sensitive,
}

/// Documents texte de `root` contenant un IBAN valide (clé mod 97), un numéro de carte
/// valide (Luhn) ou un secret (clé d'API, mot de passe). Détection 100 % locale.
pub fn sensitive_files(
    root: &Path,
    rules: &ForbiddenRules,
) -> Result<Vec<SensitiveFile>, ScanError> {
    let report = scan(root, rules, Depth::Recursive)?;
    Ok(find_sensitive(report.files, None).0)
}

/// Documents sensibles dans plusieurs dossiers ; un fichier resté dans le cloud n'est jamais
/// lu. `true` si la recherche est allée au bout.
pub fn sensitive_in(
    roots: &[PathBuf],
    rules: &ForbiddenRules,
    cloud: &dyn crate::cloud::CloudSync,
    deadline: Option<std::time::Instant>,
) -> (Vec<SensitiveFile>, bool) {
    find_sensitive(local_files(roots, rules, cloud), deadline)
}

/// Dossier où « Documents sensibles » met les documents à l'abri. Ce qui s'y trouve déjà
/// n'est plus proposé (sinon chaque clic le déplacerait sur lui-même).
pub const SAFE_FOLDER: &str = "Documents sensibles";

/// Le fichier est-il déjà rangé dans un dossier « Documents sensibles » ?
pub fn already_put_away(path: &Path) -> bool {
    let safe = fold(SAFE_FOLDER);
    path.parent().is_some_and(|dir| {
        dir.components()
            .any(|c| fold(&c.as_os_str().to_string_lossy()) == safe)
    })
}

/// Noms qui trahissent un document sensible (repliés : sans accents ni majuscules).
const SENSITIVE_NAMES: [(&str, &str); 22] = [
    ("rib", "RIB"),
    ("releve d'identite bancaire", "RIB"),
    ("releve identite bancaire", "RIB"),
    ("iban", "RIB"),
    ("passeport", "pièce d'identité"),
    ("passport", "pièce d'identité"),
    ("carte d'identite", "pièce d'identité"),
    ("carte identite", "pièce d'identité"),
    ("cni", "pièce d'identité"),
    ("permis de conduire", "pièce d'identité"),
    ("avis d'imposition", "impôts"),
    ("avis imposition", "impôts"),
    ("impot", "impôts"),
    ("declaration de revenus", "impôts"),
    ("fiche de paie", "fiche de paie"),
    ("bulletin de salaire", "fiche de paie"),
    ("bulletin de paie", "fiche de paie"),
    ("payslip", "fiche de paie"),
    ("mot de passe", "mots de passe"),
    ("mots de passe", "mots de passe"),
    ("password", "mots de passe"),
    ("carte vitale", "santé"),
];

/// Ce que le nom d'un fichier laisse deviner (« RIB.pdf », « Passeport scan.jpg »…).
pub fn sensitive_name(path: &Path) -> Option<&'static str> {
    let name = fold(&path.file_stem()?.to_string_lossy());
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).collect();
    SENSITIVE_NAMES.iter().find_map(|(pattern, label)| {
        let hit = if pattern.contains(' ') || pattern.contains('\'') {
            name.contains(pattern)
        } else {
            // Mot entier (ou suivi de chiffres) : « rib » oui, « tribune » non.
            words.iter().any(|w| {
                w.strip_prefix(pattern).is_some_and(|rest| {
                    rest.is_empty() || rest.chars().all(|c| c.is_ascii_digit() || c == 's')
                })
            })
        };
        hit.then_some(*label)
    })
}

fn find_sensitive(
    files: Vec<crate::scan::FileEntry>,
    deadline: Option<std::time::Instant>,
) -> (Vec<SensitiveFile>, bool) {
    let files: Vec<crate::scan::FileEntry> = files
        .into_iter()
        .filter(|file| !already_put_away(&file.path))
        .collect();
    // Le contenu d'abord (IBAN vérifié, carte valide, secret), Word et Excel compris ;
    // sinon le nom (« RIB.pdf », un scan de passeport…). Fichiers lus en parallèle.
    let stop = crate::parallel::Stop {
        deadline,
        limit: None,
    };
    let (kinds, complete) = crate::parallel::map(&files, stop, |file| {
        crate::assistant::readable_text(&file.path, file.identity.size)
            .and_then(|text| detect(&text))
            .or_else(|| sensitive_name(&file.path).map(Sensitive::Named))
    });
    let out = files
        .into_iter()
        .zip(kinds)
        .filter_map(|(file, kind)| {
            kind.map(|kind| SensitiveFile {
                path: file.path,
                identity: file.identity,
                kind,
            })
        })
        .collect();
    (out, complete)
}

/// Premier motif sensible trouvé dans `text`.
pub fn detect(text: &str) -> Option<Sensitive> {
    if contains_iban(text) {
        Some(Sensitive::Iban)
    } else if contains_card(text) {
        Some(Sensitive::CardNumber)
    } else if contains_secret(text) {
        Some(Sensitive::Secret)
    } else {
        None
    }
}

fn contains_iban(text: &str) -> bool {
    // Espaces retirés : un IBAN s'écrit souvent par groupes de 4. La clé mod 97 filtre les
    // faux positifs ; on ne demande pas de séparateur avant (« IBAN FR76… » colle sinon).
    let compact: Vec<char> = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    (0..compact.len()).any(|start| {
        let rest = &compact[start..];
        if rest.len() < 15
            || !rest[0].is_ascii_uppercase()
            || !rest[1].is_ascii_uppercase()
            || !rest[2].is_ascii_digit()
            || !rest[3].is_ascii_digit()
        {
            return false;
        }
        let run = rest
            .iter()
            .take(34)
            .take_while(|c| c.is_ascii_alphanumeric())
            .count();
        (15..=run).any(|len| iban_valid(&rest[..len]))
    })
}

/// Clé de contrôle ISO 13616 : déplacer les 4 premiers caractères à la fin, lettres → nombres,
/// reste de la division par 97 égal à 1.
fn iban_valid(chars: &[char]) -> bool {
    let rotated = chars[4..].iter().chain(&chars[..4]);
    let mut remainder: u32 = 0;
    for c in rotated {
        let value = match c.to_digit(36) {
            Some(v) => v,
            None => return false,
        };
        remainder = if value >= 10 {
            (remainder * 100 + value) % 97
        } else {
            (remainder * 10 + value) % 97
        };
    }
    remainder == 1
}

fn contains_card(text: &str) -> bool {
    let mut digits: Vec<u32> = Vec::new();
    let check = |digits: &mut Vec<u32>| {
        let ok = (13..=19).contains(&digits.len()) && luhn(digits);
        digits.clear();
        ok
    };
    for c in text.chars() {
        match c {
            '0'..='9' => digits.push(c as u32 - '0' as u32),
            ' ' | '-' if !digits.is_empty() => {}
            _ => {
                if check(&mut digits) {
                    return true;
                }
            }
        }
    }
    check(&mut digits)
}

/// Algorithme de Luhn.
fn luhn(digits: &[u32]) -> bool {
    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(i, &d)| {
            if i % 2 == 1 {
                let x = d * 2;
                if x > 9 { x - 9 } else { x }
            } else {
                d
            }
        })
        .sum();
    sum.is_multiple_of(10)
}

fn contains_secret(text: &str) -> bool {
    let lower = text.to_lowercase();
    ["sk-ant-", "sk-proj-", "ghp_", "xoxb-"]
        .iter()
        .any(|m| lower.contains(m))
        || ["password=", "password:", "api_key", "apikey", "secret="]
            .iter()
            .any(|m| lower.contains(m))
        // Une clé privée, pas un certificat (public) : « -----BEGIN … PRIVATE KEY ».
        || lower
            .lines()
            .any(|l| l.contains("-----begin") && l.contains("private key"))
        // Un mot de passe noté, pas une phrase qui en parle : « mot de passe : … ».
        || followed_by_a_value(&lower, "mot de passe")
        || aws_access_key(text)
}

/// `label` suivi (espaces permis) de « : » ou « = », comme dans « mot de passe : 1234 ».
fn followed_by_a_value(lower: &str, label: &str) -> bool {
    lower.match_indices(label).any(|(at, _)| {
        lower[at + label.len()..]
            .chars()
            .find(|c| !c.is_whitespace())
            .is_some_and(|c| c == ':' || c == '=')
    })
}

/// Identifiant de clé AWS : « AKIA » en majuscules suivi de 16 majuscules ou chiffres, et
/// non un mot qui le contient (« Slovakia »).
fn aws_access_key(text: &str) -> bool {
    text.match_indices("AKIA").any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let rest: Vec<char> = text[at + 4..].chars().take(17).collect();
        !before.is_some_and(|c| c.is_ascii_alphanumeric())
            && rest.len() >= 16
            && rest[..16]
                .iter()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            && !rest.get(16).is_some_and(|c| c.is_ascii_alphanumeric())
    })
}

/// Ce qui prend de la place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskUsage {
    pub total: u64,
    pub files: usize,
    pub largest_files: Vec<(PathBuf, u64)>,
    pub largest_folders: Vec<(PathBuf, u64)>,
    pub by_type: Vec<(String, u64)>,
}

/// Tailles **mesurées** sous `root` (zones interdites exclues).
pub fn disk_usage(root: &Path, rules: &ForbiddenRules) -> Result<DiskUsage, ScanError> {
    let report = scan(root, rules, Depth::Recursive)?;
    let mut folders: BTreeMap<PathBuf, u64> = BTreeMap::new();
    let mut types: BTreeMap<String, u64> = BTreeMap::new();
    let mut total = 0u64;
    for file in &report.files {
        let size = file.identity.size;
        total = total.saturating_add(size);
        if let Ok(relative) = file.path.strip_prefix(&report.root)
            && let Some(first) = relative.components().next()
            && relative.components().count() > 1
        {
            *folders.entry(report.root.join(first)).or_default() += size;
        }
        let category = crate::plan::Category::of(&file.path)
            .folder_name()
            .to_owned();
        *types.entry(category).or_default() += size;
    }
    let mut largest_files: Vec<_> = report
        .files
        .iter()
        .map(|f| (f.path.clone(), f.identity.size))
        .collect();
    largest_files.sort_by_key(|f| std::cmp::Reverse(f.1));
    largest_files.truncate(15);
    let mut largest_folders: Vec<_> = folders.into_iter().collect();
    largest_folders.sort_by_key(|f| std::cmp::Reverse(f.1));
    largest_folders.truncate(15);
    let mut by_type: Vec<_> = types.into_iter().collect();
    by_type.sort_by_key(|t| std::cmp::Reverse(t.1));
    Ok(DiskUsage {
        total,
        files: report.files.len(),
        largest_files,
        largest_folders,
        by_type,
    })
}

/// Un élément d'un dossier et la place qu'il occupe sur le disque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpaceEntry {
    pub path: PathBuf,
    /// Place réellement occupée (blocs alloués sous Unix, taille ailleurs).
    pub bytes: u64,
    pub files: u64,
    pub is_dir: bool,
    /// Faux si la mesure a été arrêtée avant la fin (la taille est alors un minimum).
    pub complete: bool,
    /// Zone que macOS protège (Bibliothèque, photothèque…) : pas mesurée, pour ne pas
    /// déclencher de demandes d'accès aux données des autres applications.
    pub protected: bool,
}

/// Zones jamais parcourues par la mesure : données d'applications, système, photothèques.
fn guarded(path: &Path, rules: &ForbiddenRules) -> bool {
    use crate::forbidden::ForbiddenReason::{AppConfig, MediaLibrary, System};
    matches!(
        rules.check(&path.to_string_lossy()),
        Some(AppConfig | MediaLibrary | System)
    )
}

fn occupied(meta: &fs::Metadata) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        meta.blocks().saturating_mul(512)
    }
    #[cfg(not(unix))]
    {
        meta.len()
    }
}

fn measure_entry(
    path: &Path,
    rules: &ForbiddenRules,
    deadline: Option<std::time::Instant>,
) -> SpaceEntry {
    let mut entry = SpaceEntry {
        path: path.to_path_buf(),
        bytes: 0,
        files: 0,
        is_dir: false,
        complete: true,
        protected: false,
    };
    let Ok(meta) = fs::symlink_metadata(path) else {
        return entry;
    };
    entry.is_dir = meta.is_dir();
    if guarded(path, rules) {
        entry.protected = true;
        return entry;
    }
    entry.bytes = occupied(&meta);
    if !entry.is_dir {
        entry.files = 1;
        return entry;
    }
    // Ni liens suivis, ni autre volume traversé, ni zone protégée ; ce qui est illisible est
    // simplement sauté.
    for item in walkdir::WalkDir::new(path)
        .follow_links(false)
        .same_file_system(true)
        .min_depth(1)
        .into_iter()
        .filter_entry(|e| !(e.file_type().is_dir() && guarded(e.path(), rules)))
        .flatten()
    {
        if deadline.is_some_and(|d| std::time::Instant::now() > d) {
            entry.complete = false;
            break;
        }
        if let Ok(meta) = item.metadata() {
            entry.bytes = entry.bytes.saturating_add(occupied(&meta));
            if !meta.is_dir() {
                entry.files += 1;
            }
        }
    }
    entry
}

/// Place occupée par tout le contenu de `dir` (blocs alloués), nombre de fichiers, et `true`
/// si la mesure est allée au bout. Lecture seule, aucun lien suivi, aucun autre volume
/// traversé. Erreur si `dir` lui-même ne peut pas être lu (accès refusé par macOS…).
pub fn measure_tree(
    dir: &Path,
    deadline: Option<std::time::Instant>,
) -> io::Result<(u64, u64, bool)> {
    fs::read_dir(dir)?;
    let mut bytes = 0u64;
    let mut files = 0u64;
    for item in walkdir::WalkDir::new(dir)
        .follow_links(false)
        .same_file_system(true)
        .min_depth(1)
        .into_iter()
        .flatten()
    {
        if deadline.is_some_and(|d| std::time::Instant::now() > d) {
            return Ok((bytes, files, false));
        }
        if let Ok(meta) = item.metadata() {
            bytes = bytes.saturating_add(occupied(&meta));
            if !meta.is_dir() {
                files += 1;
            }
        }
    }
    Ok((bytes, files, true))
}

/// Place occupée par chaque élément direct de `dir`, du plus gros au plus petit. Les dossiers
/// sont mesurés en entier, plusieurs à la fois. Lecture seule : rien n'est modifié, aucun
/// lien n'est suivi, les zones protégées par macOS ne sont pas parcourues ; ce qui est
/// illisible est compté pour zéro. Arrêt à `deadline`.
pub fn space_by_child(
    dir: &Path,
    rules: &ForbiddenRules,
    deadline: Option<std::time::Instant>,
) -> io::Result<Vec<SpaceEntry>> {
    let children: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    let queue = std::sync::Mutex::new(children);
    let results = std::sync::Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let next = match queue.lock() {
                        Ok(mut q) => q.pop(),
                        Err(_) => None,
                    };
                    let Some(path) = next else { break };
                    let measured = measure_entry(&path, rules, deadline);
                    if let Ok(mut r) = results.lock() {
                        r.push(measured);
                    }
                }
            });
        }
    });
    let mut entries = results.into_inner().unwrap_or_default();
    entries.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
    Ok(entries)
}

/// Un dossier vide (ou qui ne contient que des fichiers déposés par le système).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmptyFolder {
    pub path: PathBuf,
    pub modified: Option<SystemTime>,
}

/// Dossiers vides de `root`, les plus hauts seulement (« A/B/ » vides → « A » seul). Jamais
/// la racine ni ses dossiers principaux (Bureau, Documents, Musique…, voir
/// [`account_folders`]), jamais dans une zone interdite (dépôt git, dépendances, dossier
/// caché…) : un dossier qui en contient une n'est pas vide.
pub fn empty_folders(root: &Path, rules: &ForbiddenRules) -> Result<Vec<EmptyFolder>, ScanError> {
    Ok(empty_folders_until(root, rules, None)?.0)
}

/// Comme [`empty_folders`], mais s'arrête à `deadline` (tout le dossier personnel peut être
/// long à parcourir). Renvoie aussi `true` si le parcours est allé au bout. Un dossier dont
/// le contenu n'a pas été vu en entier n'est jamais annoncé vide.
pub fn empty_folders_until(
    root: &Path,
    rules: &ForbiddenRules,
    deadline: Option<std::time::Instant>,
) -> Result<(Vec<EmptyFolder>, bool), ScanError> {
    let root = scan(root, rules, Depth::TopLevel)?.root;
    let main = account_folders(&root);
    let mut complete = true;
    let mut dirs: Vec<PathBuf> = Vec::new();
    // Dossiers qui contiennent quelque chose (directement ou plus bas).
    let mut busy: std::collections::BTreeSet<PathBuf> = std::collections::BTreeSet::new();
    let mark = |path: &Path, busy: &mut std::collections::BTreeSet<PathBuf>| {
        for ancestor in path.ancestors() {
            if ancestor == root || !busy.insert(ancestor.to_path_buf()) {
                break;
            }
        }
    };
    let mut walker = walkdir::WalkDir::new(&root)
        .follow_links(false)
        .same_file_system(true)
        .min_depth(1)
        .into_iter();
    while let Some(entry) = walker.next() {
        if deadline.is_some_and(|d| std::time::Instant::now() > d) {
            // Parcours en profondeur : seuls les dossiers en cours (parents de l'entrée
            // actuelle) ne sont pas vus en entier ; ils comptent comme non vides.
            if let Ok(entry) = &entry {
                mark(entry.path(), &mut busy);
            }
            complete = false;
            break;
        }
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                // Illisible : on ne sait pas ce qu'il contient, donc ni lui ni ses parents.
                if let Some(path) = error.path() {
                    mark(path, &mut busy);
                }
                continue;
            }
        };
        let path = entry.path();
        if entry.file_type().is_dir() {
            let forbidden = rules.check(&path.to_string_lossy()).is_some()
                || !matches!(content_rule(path, rules.platform()), Ok(None));
            if forbidden {
                mark(path, &mut busy);
                walker.skip_current_dir();
            } else if !main.iter().any(|m| m == path) {
                dirs.push(path.to_path_buf());
            }
        } else {
            let clutter = entry.file_type().is_file()
                && crate::policy::SYSTEM_CLUTTER
                    .iter()
                    .any(|name| entry.file_name() == std::ffi::OsStr::new(name));
            if !clutter {
                mark(path, &mut busy);
            }
        }
    }
    let empty: std::collections::BTreeSet<PathBuf> =
        dirs.into_iter().filter(|d| !busy.contains(d)).collect();
    let found = empty
        .iter()
        .filter(|d| d.parent().is_none_or(|p| !empty.contains(p)))
        .map(|d| EmptyFolder {
            path: d.clone(),
            modified: fs::symlink_metadata(d).and_then(|m| m.modified()).ok(),
        })
        .collect();
    Ok((found, complete))
}

/// Rapprochements de sens simples pour la recherche (sans IA, sans réseau).
const SYNONYMS: [(&str, &[&str]); 8] = [
    ("energie", &["electricite", "edf", "gaz"]),
    ("electricite", &["edf", "energie"]),
    ("photo", &["img", "dsc", "jpg", "heic", "photos"]),
    ("facture", &["invoice", "factures"]),
    ("video", &["mov", "mp4", "videos"]),
    ("musique", &["mp3", "podcast", "m4a"]),
    ("cv", &["curriculum"]),
    ("capture", &["screenshot", "capture d'ecran"]),
];

/// Mots vides ignorés dans une recherche ou une question (« où est ma facture ? »).
const STOP_WORDS: &[&str] = &[
    "de",
    "du",
    "la",
    "le",
    "les",
    "ma",
    "mon",
    "mes",
    "un",
    "une",
    "des",
    "ou",
    "est",
    "sont",
    "fichier",
    "fichiers",
    "document",
    "documents",
    "passe",
    "passee",
    "passes",
    "trouve",
    "trouver",
    "retrouve",
    "retrouver",
    "cherche",
    "chercher",
    "range",
    "rangee",
    "ranges",
    "mis",
    "mise",
    "quel",
    "quelle",
    "quels",
    "quelles",
    "il",
    "elle",
    "en",
    "et",
    "au",
    "aux",
    "sur",
    "dans",
    "pour",
    "par",
    "qui",
    "que",
    "je",
    "me",
    "ton",
    "tes",
    // Questions posées en anglais (interface traduite).
    "where",
    "is",
    "are",
    "my",
    "the",
    "an",
    "file",
    "files",
    "find",
    "which",
    "what",
    "did",
    "go",
    "went",
    "put",
    "moved",
    "of",
    "in",
    "to",
    "it",
    "can",
    "you",
    "me",
    "please",
];

/// Mots significatifs d'une requête, sans accents ni majuscules.
pub(crate) fn query_terms(query: &str) -> Vec<String> {
    fold(query)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() > 1 && !STOP_WORDS.contains(t))
        .map(str::to_owned)
        .collect()
}

/// Pertinence d'un texte déjà replié (`fold`) pour ces mots : 3 par mot présent, 2 par
/// rapprochement de sens, 1 par début de mot commun.
pub(crate) fn relevance(haystack: &str, terms: &[String]) -> u32 {
    let mut score = 0;
    for term in terms {
        if haystack.contains(term.as_str()) {
            score += 3;
        } else if let Some((_, related)) = SYNONYMS.iter().find(|(word, _)| word == term)
            && related.iter().any(|r| haystack.contains(r))
        {
            score += 2;
        } else if term.chars().all(|c| c.is_ascii_digit()) {
            continue;
        } else if haystack
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| w.len() > 3 && term.starts_with(w))
        {
            score += 1;
        }
    }
    score
}

/// Recherche par mots dans les noms et dossiers, accents et casse ignorés, avec quelques
/// rapprochements de sens. Renvoie les fichiers triés par pertinence.
pub fn search(
    root: &Path,
    rules: &ForbiddenRules,
    query: &str,
) -> Result<Vec<(PathBuf, u32)>, ScanError> {
    let report = scan(root, rules, Depth::Recursive)?;
    let terms = query_terms(query);
    if terms.is_empty() {
        return Ok(Vec::new());
    }
    let mut hits = Vec::new();
    for file in report.files {
        let relative = file.path.strip_prefix(&report.root).unwrap_or(&file.path);
        let score = relevance(&fold(&relative.to_string_lossy()), &terms);
        if score > 0 {
            hits.push((file.path, score));
        }
    }
    hits.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    hits.truncate(50);
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_marks_are_recognised_but_plain_numbers_are_not() {
        assert_eq!(version_base("rapport (2)"), ("rapport".into(), true));
        assert_eq!(version_base("Rapport - Copie"), ("rapport".into(), true));
        assert_eq!(version_base("rapport copie 3"), ("rapport".into(), true));
        assert_eq!(version_base("Copie de rapport"), ("rapport".into(), true));
        assert_eq!(version_base("Copy of report (1)"), ("report".into(), true));
        assert_eq!(version_base("rapport"), ("rapport".into(), false));
        assert_eq!(version_base("cours 2"), ("cours 2".into(), false));
        assert_eq!(version_base("photocopie"), ("photocopie".into(), false));
        assert_eq!(version_base("(1)"), ("(1)".into(), false));
    }

    #[test]
    fn iban_needs_a_valid_check_key() {
        assert_eq!(
            detect("RIB : FR76 3000 6000 0112 3456 7890 189"),
            Some(Sensitive::Iban)
        );
        assert_eq!(detect("FR76 3000 6000 0112 3456 7890 188"), None);
        assert_eq!(
            detect("IBAN FR76 3000 6000 0112 3456 7890 189"),
            Some(Sensitive::Iban)
        );
    }

    // Scenario: Faux positif évité
    #[test]
    fn card_numbers_need_a_valid_luhn_key() {
        assert_eq!(
            detect("carte 4111 1111 1111 1111"),
            Some(Sensitive::CardNumber)
        );
        assert_eq!(detect("commande 4111 1111 1111 1112"), None);
    }

    #[test]
    fn secrets_are_recognised() {
        assert_eq!(detect("api_key=abc"), Some(Sensitive::Secret));
        assert_eq!(
            detect("-----BEGIN OPENSSH PRIVATE KEY-----"),
            Some(Sensitive::Secret)
        );
        assert_eq!(detect("liste de courses"), None);
        assert_eq!(
            detect("wifi\nmot de passe : 8f3k2"),
            Some(Sensitive::Secret)
        );
        assert_eq!(detect("Mot de passe= x"), Some(Sensitive::Secret));
        assert_eq!(detect("cle AKIAIOSFODNN7EXAMPLE"), Some(Sensitive::Secret));
    }

    // Bug : « Slovakia » contient « akia » et une phrase qui parle d'un mot de passe n'en
    // contient pas ; les deux étaient signalés « mot de passe ou clé d'API ».
    #[test]
    fn words_that_only_look_like_secrets_are_not_flagged() {
        assert_eq!(detect("Prague, Bratislava (Slovakia), Vienne."), None);
        assert_eq!(
            detect("Cours réseau : changez votre mot de passe tous les 3 mois."),
            None
        );
        assert_eq!(detect("-----BEGIN CERTIFICATE-----"), None);
        assert_eq!(detect("XAKIAIOSFODNN7EXAMPLE"), None);
    }
}
