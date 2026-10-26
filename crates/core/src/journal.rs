//! Journal des opérations sur les fichiers : une ligne JSON par événement, ajoutée et
//! synchronisée sur disque (fsync) **avant** l'action qu'elle annonce.
//!
//! Le journal ne contient que des chemins et des identités, jamais le contenu d'un fichier.
//! Une dernière ligne coupée par un crash est ignorée à la lecture et isolée à l'ouverture.

use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::identity::FileIdentity;
use crate::trash::TrashedItem;

/// Sens d'une opération : rangement, ou annulation d'un rangement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    Apply,
    Undo,
}

/// Un événement du journal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Record {
    BatchStarted {
        batch: u64,
        root: PathBuf,
        direction: Direction,
        /// Lot annulé (seulement pour `Direction::Undo`).
        undoes: Option<u64>,
        at_unix: u64,
    },
    /// Dossier créé par l'organisateur (supprimé à l'annulation s'il est resté vide).
    DirCreated {
        batch: u64,
        path: PathBuf,
    },
    /// Intention, écrite avant d'agir : déplacer `from` vers `to`.
    Intent {
        batch: u64,
        seq: u32,
        from: PathBuf,
        to: PathBuf,
        identity: FileIdentity,
    },
    /// L'intention `seq` a été menée à bien.
    Done {
        batch: u64,
        seq: u32,
    },
    /// L'intention `seq` n'a pas eu lieu (nom déjà pris, erreur) : rien n'a bougé.
    Abandoned {
        batch: u64,
        seq: u32,
    },
    BatchFinished {
        batch: u64,
    },
    /// Intention, écrite avant d'agir : mettre `path` à la corbeille.
    TrashIntent {
        batch: u64,
        seq: u32,
        path: PathBuf,
        identity: Option<FileIdentity>,
    },
    /// L'intention `seq` a abouti ; `item` permet de restaurer.
    Trashed {
        batch: u64,
        seq: u32,
        item: TrashedItem,
    },
    /// Annulation : l'élément `target_seq` du lot `target_batch` est revenu en place.
    Restored {
        batch: u64,
        target_batch: u64,
        target_seq: u32,
    },
    /// Intention, écrite avant d'agir : archiver `folder` dans `archive`.
    ArchiveIntent {
        batch: u64,
        seq: u32,
        folder: PathBuf,
        archive: PathBuf,
    },
    /// Le fichier d'archive de l'intention `seq` a été créé par l'organisateur (identité
    /// notée juste après `create_new`) : seul celui-là pourra être jeté après un crash.
    ArchiveCreated {
        batch: u64,
        seq: u32,
        identity: FileIdentity,
    },
    /// Annulation : l'élément `target_seq` du lot `target_batch` n'est plus restaurable
    /// (corbeille vidée…) ; il ne sera plus recherché.
    RestoreGivenUp {
        batch: u64,
        target_batch: u64,
        target_seq: u32,
    },
    /// L'archive `seq` a été écrite et relue : elle contient exactement le dossier.
    ArchiveVerified {
        batch: u64,
        seq: u32,
    },
    /// Intention, écrite avant d'agir : copier `from` vers `to` (création exclusive).
    CopyIntent {
        batch: u64,
        seq: u32,
        from: PathBuf,
        to: PathBuf,
    },
    /// La copie `seq` a été créée par l'organisateur (identité notée juste après
    /// `create_new`) : seule celle-là pourra être jetée après un crash.
    CopyCreated {
        batch: u64,
        seq: u32,
        identity: FileIdentity,
    },
    /// La copie `seq` a été écrite et relue : identique à l'original. `identity` est celle
    /// du fichier fini (pour ne jeter, à l'annulation, que cette copie-là).
    CopyVerified {
        batch: u64,
        seq: u32,
        identity: FileIdentity,
    },
}

impl Record {
    fn batch(&self) -> u64 {
        match self {
            Record::BatchStarted { batch, .. }
            | Record::DirCreated { batch, .. }
            | Record::Intent { batch, .. }
            | Record::Done { batch, .. }
            | Record::Abandoned { batch, .. }
            | Record::BatchFinished { batch }
            | Record::TrashIntent { batch, .. }
            | Record::Trashed { batch, .. }
            | Record::Restored { batch, .. }
            | Record::ArchiveIntent { batch, .. }
            | Record::ArchiveVerified { batch, .. }
            | Record::ArchiveCreated { batch, .. }
            | Record::RestoreGivenUp { batch, .. }
            | Record::CopyIntent { batch, .. }
            | Record::CopyCreated { batch, .. }
            | Record::CopyVerified { batch, .. } => *batch,
        }
    }
}

/// Erreur du journal : sans journal fiable, on n'agit pas.
#[derive(Debug)]
pub enum JournalError {
    Io(std::io::Error),
    /// Une autre instance (application, CLI) a déjà ouvert ce journal.
    InUse,
    /// Une écriture précédente a échoué : il faut rouvrir le journal avant d'écrire encore.
    Broken,
    /// Ligne illisible ailleurs qu'en dernière position : le journal a été altéré.
    Corrupted {
        line: usize,
        message: String,
    },
}

impl fmt::Display for JournalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JournalError::Io(error) => write!(f, "journal inaccessible : {error}"),
            JournalError::InUse => f.write_str("journal déjà utilisé par une autre instance"),
            JournalError::Broken => {
                f.write_str("une écriture du journal a échoué : rouvrir avant de continuer")
            }
            JournalError::Corrupted { line, message } => {
                write!(f, "journal altéré à la ligne {line} : {message}")
            }
        }
    }
}

impl std::error::Error for JournalError {}

impl From<std::io::Error> for JournalError {
    fn from(error: std::io::Error) -> Self {
        JournalError::Io(error)
    }
}

/// Journal ouvert en ajout.
#[derive(Debug)]
pub struct Journal {
    file: File,
    broken: bool,
}

impl Journal {
    /// Ouvre (ou crée) le journal et le verrouille pour ce processus. Si la dernière ligne a
    /// été coupée par un crash, un saut de ligne l'isole pour que les ajouts suivants
    /// restent lisibles.
    pub fn open(path: &Path) -> Result<Self, JournalError> {
        let mut file = OpenOptions::new()
            .create(true)
            .read(true)
            .append(true)
            .open(path)?;
        // Deux écrivains obtiendraient le même numéro de lot : un seul à la fois.
        file.try_lock().map_err(|error| match error {
            std::fs::TryLockError::WouldBlock => JournalError::InUse,
            std::fs::TryLockError::Error(error) => JournalError::Io(error),
        })?;
        let len = file.metadata()?.len();
        if len > 0 {
            let mut last = [0u8; 1];
            file.seek(SeekFrom::Start(len - 1))?;
            file.read_exact(&mut last)?;
            if last[0] != b'\n' {
                file.write_all(b"\n")?;
                file.sync_all()?;
            }
        }
        Ok(Journal {
            file,
            broken: false,
        })
    }

    /// Ajoute un événement et attend qu'il soit écrit sur le disque.
    ///
    /// En cas d'échec (disque plein…), la ligne partielle est retirée et le journal refuse
    /// toute nouvelle écriture jusqu'à sa réouverture : une ligne collée à un morceau
    /// rendrait le journal illisible.
    pub fn append(&mut self, record: &Record) -> Result<(), JournalError> {
        if self.broken {
            return Err(JournalError::Broken);
        }
        let mut line = serde_json::to_vec(record).map_err(std::io::Error::other)?;
        line.push(b'\n');
        let before = self.file.metadata()?.len();
        let written = self
            .file
            .write_all(&line)
            .and_then(|()| self.file.sync_all());
        if let Err(error) = written {
            self.broken = true;
            // Au mieux on retire le morceau ; sinon `open` l'isolera à la réouverture.
            let _truncated = self.file.set_len(before);
            return Err(error.into());
        }
        Ok(())
    }

    /// Vide le journal à la demande de l'utilisateur (« Effacer mes données ») : l'historique
    /// et l'annulation des rangements passés disparaissent ; les fichiers, eux, ne bougent pas.
    /// Le fichier est vidé, jamais supprimé. Passer par `exec::forget_history`, qui vérifie
    /// qu'aucun lot n'est en cours.
    pub fn erase(&mut self) -> Result<(), JournalError> {
        self.file.set_len(0)?;
        self.file.sync_all()?;
        Ok(())
    }

    /// Tous les événements, dans l'ordre. Une dernière ligne incomplète est ignorée.
    pub fn records(&self) -> Result<Vec<Record>, JournalError> {
        // Relu par le descripteur qui tient le verrou : sous Windows, le verrou interdit la
        // lecture par tout autre descripteur, même du même processus. Les écritures se font
        // en mode ajout, la position de lecture ne les gêne pas.
        let mut file = &self.file;
        file.seek(SeekFrom::Start(0))?;
        let reader = BufReader::new(file);
        let lines: Vec<String> = reader.lines().collect::<Result<_, _>>()?;
        let last = lines.len().saturating_sub(1);
        let mut records = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            match serde_json::from_str(line) {
                Ok(record) => records.push(record),
                // Ligne coupée par un crash : soit la dernière, soit isolée par `open`
                // (et alors suivie d'une ligne vide ou de lignes valides écrites ensuite).
                Err(_) if index == last || is_torn_line(line) => {}
                Err(error) => {
                    return Err(JournalError::Corrupted {
                        line: index + 1,
                        message: error.to_string(),
                    });
                }
            }
        }
        Ok(records)
    }

    /// Prochain numéro de lot libre.
    pub fn next_batch(&self) -> Result<u64, JournalError> {
        Ok(self
            .records()?
            .iter()
            .map(Record::batch)
            .max()
            .map_or(1, |max| max + 1))
    }
}

/// Une ligne coupée est un objet JSON qui commence mais ne se termine pas.
fn is_torn_line(line: &str) -> bool {
    let line = line.trim();
    line.starts_with('{') && !line.ends_with('}')
}

#[cfg(test)]
mod tests {
    use super::*;

    type R = Result<(), Box<dyn std::error::Error>>;

    fn finished(batch: u64) -> Record {
        Record::BatchFinished { batch }
    }

    #[test]
    fn records_survive_a_reopen_in_order() -> R {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let path = dir.path().join("journal.jsonl");
        {
            let mut journal = Journal::open(&path)?;
            journal.append(&finished(1))?;
            journal.append(&finished(2))?;
        }
        let journal = Journal::open(&path)?;
        assert_eq!(journal.records()?, vec![finished(1), finished(2)]);
        assert_eq!(journal.next_batch()?, 3);
        Ok(())
    }

    #[test]
    fn a_line_torn_by_a_crash_is_ignored_and_isolated() -> R {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let path = dir.path().join("journal.jsonl");
        std::fs::write(
            &path,
            "{\"event\":\"batch_finished\",\"batch\":1}\n{\"event\":\"bat",
        )?;
        let mut journal = Journal::open(&path)?;
        assert_eq!(journal.records()?, vec![finished(1)]);
        journal.append(&finished(2))?;
        assert_eq!(journal.records()?, vec![finished(1), finished(2)]);
        Ok(())
    }

    #[test]
    fn a_second_instance_cannot_open_the_same_journal() -> R {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let path = dir.path().join("journal.jsonl");
        let _first = Journal::open(&path)?;
        assert!(matches!(Journal::open(&path), Err(JournalError::InUse)));
        Ok(())
    }

    #[test]
    fn a_corrupted_line_in_the_middle_is_an_error() -> R {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let path = dir.path().join("journal.jsonl");
        std::fs::write(
            &path,
            "{\"event\":\"batch_finished\",\"batch\":1}\nn'importe quoi\n{\"event\":\"batch_finished\",\"batch\":2}\n",
        )?;
        let journal = Journal::open(&path)?;
        assert!(matches!(
            journal.records(),
            Err(JournalError::Corrupted { line: 2, .. })
        ));
        Ok(())
    }
}
