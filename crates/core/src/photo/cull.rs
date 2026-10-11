//! Tri rapide (culling, SPEC-photo §2.3) : garder, rejeter, étoiles, étiquettes de couleur,
//! et les paires RAW + JPEG traitées ensemble (P6). Rien ne bouge ici : ce ne sont que des
//! marques, gardées chiffrées dans le coffre puis écrites en XMP (P11). Rejeter ne déplace
//! rien ; le rangement dans `Rejetées/` passe par l'aperçu et l'exécuteur (P13).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::import::{Kind, SourceFile};

/// Garder ou rejeter (ou pas encore décidé).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Choice {
    #[default]
    Undecided,
    Keep,
    Reject,
}

/// Étiquette de couleur, comme dans Lightroom (touches 6 à 9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Label {
    Red,
    Yellow,
    Green,
    Blue,
}

/// Les marques d'une photo.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    pub choice: Choice,
    /// 0 (aucune) à 5.
    pub stars: u8,
    pub label: Option<Label>,
}

/// Une action du clavier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    /// `P`
    Keep,
    /// `X`
    Reject,
    /// `U` : annule le choix (garder / rejeter).
    Unset,
    /// `0` à `5`.
    Stars(u8),
    /// `6` à `9` : pose l'étiquette, ou l'enlève si c'est déjà celle-là.
    Label(Label),
}

impl Action {
    /// L'action d'une touche ; `None` si la touche ne trie rien.
    pub fn from_key(key: &str) -> Option<Self> {
        Some(match key.to_lowercase().as_str() {
            "p" => Self::Keep,
            "x" => Self::Reject,
            "u" => Self::Unset,
            "0" => Self::Stars(0),
            "1" => Self::Stars(1),
            "2" => Self::Stars(2),
            "3" => Self::Stars(3),
            "4" => Self::Stars(4),
            "5" => Self::Stars(5),
            "6" => Self::Label(Label::Red),
            "7" => Self::Label(Label::Yellow),
            "8" => Self::Label(Label::Green),
            "9" => Self::Label(Label::Blue),
            _ => return None,
        })
    }
}

impl Mark {
    /// La marque après `action`.
    pub fn apply(self, action: Action) -> Self {
        match action {
            Action::Keep => Self {
                choice: Choice::Keep,
                ..self
            },
            Action::Reject => Self {
                choice: Choice::Reject,
                ..self
            },
            Action::Unset => Self {
                choice: Choice::Undecided,
                ..self
            },
            Action::Stars(stars) => Self {
                stars: stars.min(5),
                ..self
            },
            Action::Label(label) => Self {
                label: (self.label != Some(label)).then_some(label),
                ..self
            },
        }
    }
}

/// Filtre de la grille.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Filter {
    All,
    Kept,
    Rejected,
    Undecided,
    MinStars(u8),
    Label(Label),
}

impl Filter {
    pub fn matches(self, mark: Mark) -> bool {
        match self {
            Self::All => true,
            Self::Kept => mark.choice == Choice::Keep,
            Self::Rejected => mark.choice == Choice::Reject,
            Self::Undecided => mark.choice == Choice::Undecided,
            Self::MinStars(n) => mark.stars >= n,
            Self::Label(label) => mark.label == Some(label),
        }
    }
}

/// Une photo de la grille : un fichier, ou une paire RAW + JPEG (P6) traitée comme un tout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shot {
    /// Fichier qui fournit l'aperçu (le RAW s'il y en a un).
    pub main: SourceFile,
    /// Tous les fichiers de la photo (RAW, JPEG…), marqués ensemble.
    pub members: Vec<PathBuf>,
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Regroupe les fichiers d'une séance en photos : un RAW et un JPEG/HEIC de même nom (dans
/// le même dossier, ou dans `RAW/` et `JPEG/` de la même séance) forment une seule photo.
/// Les vidéos restent seules.
pub fn shots(files: Vec<SourceFile>) -> Vec<Shot> {
    // Clé de regroupement : dossier de la séance + nom sans extension.
    let session_of = |path: &Path| -> PathBuf {
        let parent = path.parent().unwrap_or(Path::new(""));
        let name = parent
            .file_name()
            .map(|n| n.to_string_lossy().to_uppercase());
        match name.as_deref() {
            Some("RAW" | "JPEG") => parent.parent().unwrap_or(parent).to_path_buf(),
            _ => parent.to_path_buf(),
        }
    };
    let mut groups: BTreeMap<(PathBuf, String), Vec<SourceFile>> = BTreeMap::new();
    let mut alone = Vec::new();
    for file in files {
        if file.kind == Kind::Video {
            alone.push(file);
        } else {
            groups
                .entry((session_of(&file.path), stem(&file.path)))
                .or_default()
                .push(file);
        }
    }
    let mut out: Vec<Shot> = groups
        .into_values()
        .flat_map(|mut files| {
            let raws = files.iter().filter(|f| f.kind == Kind::Raw).count();
            let images = files.len() - raws;
            if raws == 1 && images >= 1 {
                // Une paire (ou un RAW avec ses JPEG/HEIC) : une seule photo, RAW en tête.
                files.sort_by_key(|f| f.kind != Kind::Raw);
                let members = files.iter().map(|f| f.path.clone()).collect();
                vec![Shot {
                    main: files.swap_remove(0),
                    members,
                }]
            } else {
                files
                    .into_iter()
                    .map(|f| Shot {
                        members: vec![f.path.clone()],
                        main: f,
                    })
                    .collect()
            }
        })
        .chain(alone.into_iter().map(|f| Shot {
            members: vec![f.path.clone()],
            main: f,
        }))
        .collect();
    out.sort_by(|a, b| (a.main.modified, &a.main.path).cmp(&(b.main.modified, &b.main.path)));
    out
}

/// Les marques d'une séance, par chemin de fichier (chiffrées dans le coffre).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marks {
    marks: BTreeMap<PathBuf, Mark>,
}

impl Marks {
    pub fn get(&self, path: &Path) -> Mark {
        self.marks.get(path).copied().unwrap_or_default()
    }

    /// Donne la même marque à tous les fichiers d'une photo (reprise d'un XMP).
    pub fn set(&mut self, members: &[PathBuf], mark: Mark) {
        for path in members {
            if mark == Mark::default() {
                self.marks.remove(path);
            } else {
                self.marks.insert(path.clone(), mark);
            }
        }
    }

    /// Applique `action` à une photo : à **tous** ses fichiers (paire RAW + JPEG), qui
    /// prennent la même marque, celle du premier après l'action.
    pub fn apply(&mut self, members: &[PathBuf], action: Action) -> Mark {
        let mark = members
            .first()
            .map(|first| self.get(first))
            .unwrap_or_default()
            .apply(action);
        for path in members {
            if mark == Mark::default() {
                self.marks.remove(path);
            } else {
                self.marks.insert(path.clone(), mark);
            }
        }
        mark
    }
}

// --- P13 : séances et lots de suggestions ----------------------------------------------------

/// Écart par défaut qui sépare deux séances : plus de 2 h sans photo.
pub const DEFAULT_SESSION_GAP_SECS: u64 = 2 * 3600;

/// Découpe des photos (déjà dans l'ordre de prise de vue) en séances : une nouvelle séance
/// commence après plus de `gap_secs` sans photo. Renvoie les indices de chaque séance.
pub fn sessions(times: &[u64], gap_secs: u64) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..times.len()).collect();
    order.sort_by_key(|&i| times[i]);
    let mut out: Vec<Vec<usize>> = Vec::new();
    let mut last: Option<u64> = None;
    for i in order {
        let starts_new = last.is_none_or(|l| times[i].saturating_sub(l) > gap_secs);
        if starts_new {
            out.push(Vec::new());
        }
        if let Some(group) = out.last_mut() {
            group.push(i);
        }
        last = Some(times[i]);
    }
    out
}

/// Accepte des rejets suggérés en **un seul lot** : seules les photos encore « à trier »
/// deviennent rejetées (un « garder » n'est jamais écrasé). Renvoie l'état d'avant, pour
/// annuler le lot, et le nombre de photos changées.
pub fn accept_rejects(marks: &mut Marks, suggested: &[Vec<PathBuf>]) -> (Marks, usize) {
    let before = marks.clone();
    let mut changed = 0;
    for members in suggested {
        let Some(first) = members.first() else {
            continue;
        };
        if marks.get(first).choice == Choice::Undecided {
            marks.apply(members, Action::Reject);
            changed += 1;
        }
    }
    (before, changed)
}
