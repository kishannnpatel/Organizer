//! Inventaire d'un dossier, en lecture seule.
//!
//! Le scan ne modifie rien. Il écarte ce que l'organisateur ne doit jamais toucher :
//! listes de §3.11 (`forbidden`), dépôts git, `node_modules`, environnements virtuels,
//! liens symboliques. Chaque élément écarté est rapporté avec sa raison.

use std::fmt;
use std::path::{Path, PathBuf};

use walkdir::WalkDir;

use crate::forbidden::{ForbiddenReason, ForbiddenRules, Platform, package_reason};
use crate::identity::FileIdentity;

/// Jusqu'où descendre sous la racine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    /// Seulement les fichiers posés directement dans la racine (usage par défaut).
    TopLevel,
    /// Toute l'arborescence, en sautant les sous-arbres interdits.
    Recursive,
}

/// Un fichier ordinaire candidat au rangement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub path: PathBuf,
    pub identity: FileIdentity,
}

/// Pourquoi un élément n'est pas candidat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipReason {
    Forbidden(ForbiddenReason),
    SymbolicLink,
    /// Socket, FIFO, périphérique… : rien qu'un organisateur doive déplacer.
    NotARegularFile,
    /// Lecture impossible (droits, fichier disparu pendant le scan…), avec le message de l'OS.
    Unreadable(String),
}

/// Un élément écarté, gardé pour l'affichage (« pourquoi ce fichier n'est pas proposé »).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    pub path: PathBuf,
    pub reason: SkipReason,
}

/// Résultat d'un scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanReport {
    /// Racine résolue (chemin canonique).
    pub root: PathBuf,
    pub files: Vec<FileEntry>,
    pub skipped: Vec<Skipped>,
}

/// Échec du scan entier (par opposition à un élément écarté).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanError {
    /// La racine n'existe pas ou n'est pas lisible.
    RootUnreadable { root: PathBuf, message: String },
    /// La racine n'est pas un dossier.
    RootNotADirectory(PathBuf),
    /// La racine elle-même est interdite (ou se trouve dans un dépôt git…).
    ForbiddenRoot {
        root: PathBuf,
        reason: ForbiddenReason,
    },
}

impl fmt::Display for ScanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ScanError::RootUnreadable { root, message } => {
                write!(f, "impossible de lire {} : {message}", root.display())
            }
            ScanError::RootNotADirectory(root) => {
                write!(f, "{} n'est pas un dossier", root.display())
            }
            ScanError::ForbiddenRoot { root, reason } => {
                write!(f, "{} ne peut pas être organisé : {reason}", root.display())
            }
        }
    }
}

impl std::error::Error for ScanError {}

/// Inventorie `root` sans rien modifier.
pub fn scan(root: &Path, rules: &ForbiddenRules, depth: Depth) -> Result<ScanReport, ScanError> {
    let root = root
        .canonicalize()
        .map_err(|error| ScanError::RootUnreadable {
            root: root.to_path_buf(),
            message: error.to_string(),
        })?;
    if !root.is_dir() {
        return Err(ScanError::RootNotADirectory(root));
    }
    forbidden_root(&root, rules)?;

    let mut report = ScanReport {
        root: root.clone(),
        files: Vec::new(),
        skipped: Vec::new(),
    };
    let max_depth = match depth {
        Depth::TopLevel => 1,
        Depth::Recursive => usize::MAX,
    };
    let mut walker = WalkDir::new(&root)
        .min_depth(1)
        .max_depth(max_depth)
        .follow_links(false)
        // Ne traverse ni volume externe, ni partage réseau, ni montage cloud (FUSE).
        .same_file_system(true)
        .sort_by_file_name()
        .into_iter();

    while let Some(next) = walker.next() {
        let entry = match next {
            Ok(entry) => entry,
            Err(error) => {
                let path = error.path().map_or_else(|| root.clone(), Path::to_path_buf);
                report.skipped.push(Skipped {
                    path,
                    reason: SkipReason::Unreadable(error.to_string()),
                });
                continue;
            }
        };
        let path = entry.path().to_path_buf();
        let file_type = entry.file_type();

        if file_type.is_symlink() {
            report.skipped.push(Skipped {
                path,
                reason: SkipReason::SymbolicLink,
            });
            continue;
        }
        let mut reason = rules.check(&path.to_string_lossy());
        if reason.is_none() && file_type.is_dir() {
            match content_rule(&path, rules.platform()) {
                Ok(found) => reason = found,
                Err(error) => {
                    // Impossible de savoir si c'est un dépôt ou un paquet : on n'y entre pas.
                    walker.skip_current_dir();
                    report.skipped.push(Skipped {
                        path,
                        reason: SkipReason::Unreadable(error.to_string()),
                    });
                    continue;
                }
            }
        }
        if let Some(reason) = reason {
            if file_type.is_dir() {
                walker.skip_current_dir();
            }
            report.skipped.push(Skipped {
                path,
                reason: SkipReason::Forbidden(reason),
            });
            continue;
        }
        if file_type.is_dir() {
            continue;
        }
        if !file_type.is_file() {
            report.skipped.push(Skipped {
                path,
                reason: SkipReason::NotARegularFile,
            });
            continue;
        }
        match entry.metadata() {
            Ok(meta) => report.files.push(FileEntry {
                path,
                identity: FileIdentity::of(&meta),
            }),
            Err(error) => report.skipped.push(Skipped {
                path,
                reason: SkipReason::Unreadable(error.to_string()),
            }),
        }
    }
    Ok(report)
}

/// Règles de §3.11 qui dépendent du contenu d'un dossier.
///
/// Une erreur de lecture remonte (et vaut refus chez l'appelant) : `exists()` la
/// confondrait avec « absent » et laisserait entrer dans un dépôt illisible.
pub fn content_rule(dir: &Path, platform: Platform) -> std::io::Result<Option<ForbiddenReason>> {
    let name = dir.file_name().map(|name| name.to_string_lossy());
    if name.as_deref() == Some("node_modules") {
        return Ok(Some(ForbiddenReason::NodeModules));
    }
    if platform == Platform::MacOs
        && let Some(reason) = dir
            .extension()
            .and_then(|extension| package_reason(&extension.to_string_lossy()))
    {
        return Ok(Some(reason));
    }
    if dir.join(".git").try_exists()? || is_bare_git_repository(dir)? {
        return Ok(Some(ForbiddenReason::GitRepository));
    }
    if dir.join("pyvenv.cfg").try_exists()? || dir.join("conda-meta").try_exists()? {
        return Ok(Some(ForbiddenReason::VirtualEnv));
    }
    Ok(None)
}

/// Dépôt git « nu » (`projet.git/`) : `HEAD`, `objects/` et `refs/` à la racine.
fn is_bare_git_repository(dir: &Path) -> std::io::Result<bool> {
    Ok(dir.join("HEAD").try_exists()?
        && dir.join("objects").try_exists()?
        && dir.join("refs").try_exists()?)
}

/// La racine est interdite si elle-même, ou l'un de ses parents, l'est.
fn forbidden_root(root: &Path, rules: &ForbiddenRules) -> Result<(), ScanError> {
    let refuse = |reason| ScanError::ForbiddenRoot {
        root: root.to_path_buf(),
        reason,
    };
    if let Some(reason) = rules.check(&root.to_string_lossy()) {
        return Err(refuse(reason));
    }
    for ancestor in root.ancestors() {
        match content_rule(ancestor, rules.platform()) {
            Ok(None) => {}
            Ok(Some(reason)) => return Err(refuse(reason)),
            Err(error) => {
                return Err(ScanError::RootUnreadable {
                    root: ancestor.to_path_buf(),
                    message: error.to_string(),
                });
            }
        }
    }
    Ok(())
}
