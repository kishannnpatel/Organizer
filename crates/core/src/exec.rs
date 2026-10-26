//! Exécuteur : applique un aperçu validé, l'annule, et remet le disque d'aplomb après un
//! crash. Chaque déplacement (et chaque dossier créé) est annoncé dans le journal **avant**
//! d'avoir lieu.
//!
//! Méthode de déplacement : lien dur vers la destination, puis retrait de l'ancien nom.
//! - Le lien échoue si la destination existe : jamais d'écrasement, même en cas de course,
//!   et le système de fichiers décide lui-même des collisions (casse, Unicode).
//! - Entre les deux étapes, le fichier existe sous deux noms ; il n'existe jamais sous zéro.
//! - Un déplacement entre volumes (ou vers un système de fichiers sans liens durs, comme
//!   exFAT) est refusé pour l'instant : la copie vérifiée viendra plus tard (PLAN §9, R5).
//!
//! Sans inode (Windows), l'identité se réduit à taille + date : la reprise après crash n'y
//! retire alors **jamais** un nom de fichier, elle signale les doublons à vérifier.
//!
//! Entrée unique : `execute`, qui n'accepte qu'un lot approuvé par `policy::review`.
//! L'exécuteur revérifie malgré tout racine, dossiers interdits et identités au moment
//! d'agir (défense en profondeur).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::archive::{self, ArchiveSummary};
use crate::forbidden::{ForbiddenReason, ForbiddenRules};
use crate::identity::FileIdentity;
use crate::journal::{Direction, Journal, JournalError, Record};
use crate::policy::{Action, ApprovedBatch, ContentSummary};
use crate::scan::{self, Depth, ScanError, SkipReason};
use crate::trash::{RestoreError, Trash, TrashedItem};

/// Nombre maximal de noms essayés (« (2) », « (3) »…) avant d'abandonner un fichier.
const MAX_NUMBERED_NAMES: u32 = 999;

/// Un fichier déplacé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
    pub from: PathBuf,
    pub to: PathBuf,
}

/// Pourquoi un fichier n'a pas été déplacé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveError {
    ForbiddenSource(ForbiddenReason),
    ForbiddenDestination(ForbiddenReason),
    /// Source ou destination hors de la racine du lot (ou chemin avec `..`).
    OutsideRoot(PathBuf),
    /// Le fichier a changé (contenu, taille, date, remplacé par un lien…) depuis l'aperçu.
    SourceChanged,
    SourceMissing,
    /// Fichier en lecture seule (Windows) : son ancien nom ne pourrait pas être retiré.
    ReadOnly,
    /// Un dossier sur le chemin de la destination n'est pas un dossier ordinaire.
    DestinationUnusable(PathBuf),
    /// Pas de lien dur possible (autre volume, système de fichiers sans liens durs…).
    CannotLink(String),
    /// Nom de fichier non UTF-8 : le journal ne saurait pas le noter fidèlement.
    NotUtf8,
    TooManyNameConflicts,
    /// Le dossier contient une zone interdite (dépôt git, paquet macOS…).
    ForbiddenContent(PathBuf, ForbiddenReason),
    /// La corbeille du système a refusé ; l'élément est resté en place.
    TrashFailed(String),
    /// L'archive n'a pas pu être écrite ou ne correspond pas au dossier ; l'original est intact.
    Archive(String),
    /// Le fichier existe sous ses deux noms ; `recover` terminera le déplacement.
    Interrupted(String),
    Io(String),
}

impl fmt::Display for MoveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MoveError::ForbiddenSource(reason) => {
                write!(f, "fichier dans une zone interdite : {reason}")
            }
            MoveError::ForbiddenDestination(reason) => {
                write!(f, "destination interdite : {reason}")
            }
            MoveError::OutsideRoot(path) => {
                write!(f, "{} est hors du dossier organisé", path.display())
            }
            MoveError::SourceChanged => f.write_str("le fichier a changé depuis l'aperçu"),
            MoveError::SourceMissing => f.write_str("le fichier n'est plus là"),
            MoveError::ReadOnly => f.write_str("fichier en lecture seule"),
            MoveError::DestinationUnusable(path) => {
                write!(f, "{} n'est pas un dossier utilisable", path.display())
            }
            MoveError::CannotLink(message) => write!(
                f,
                "déplacement impossible sans copie (autre volume ou système de fichiers \
                 sans liens durs) : {message}"
            ),
            MoveError::NotUtf8 => f.write_str("nom de fichier non pris en charge (non UTF-8)"),
            MoveError::TooManyNameConflicts => f.write_str("trop de fichiers du même nom"),
            MoveError::ForbiddenContent(path, reason) => {
                write!(
                    f,
                    "contient une zone interdite ({reason}) : {}",
                    path.display()
                )
            }
            MoveError::TrashFailed(message) => write!(f, "corbeille indisponible : {message}"),
            MoveError::Archive(message) => write!(f, "archivage impossible : {message}"),
            MoveError::Interrupted(message) => write!(
                f,
                "déplacement interrompu, le fichier existe sous ses deux noms (reprise \
                 nécessaire) : {message}"
            ),
            MoveError::Io(message) => f.write_str(message),
        }
    }
}

/// Un fichier non déplacé, avec la raison. Sauf `Interrupted`, il est resté à sa place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failed {
    pub from: PathBuf,
    pub error: MoveError,
}

/// Bilan d'un lot (rangement ou annulation). Les chiffres sont ceux réellement constatés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchReport {
    pub batch: u64,
    pub moved: Vec<Moved>,
    pub failed: Vec<Failed>,
    /// Dossiers créés par le rangement et laissés en place à l'annulation (non vides).
    pub kept_dirs: Vec<PathBuf>,
    /// Éléments mis à la corbeille par ce lot.
    pub trashed: Vec<TrashedItem>,
    /// Archives écrites et vérifiées : (dossier, archive, contenu).
    pub archives: Vec<(PathBuf, PathBuf, ArchiveSummary)>,
    /// Copies écrites et relues (de l'original vers la copie) ; les originaux n'ont pas bougé.
    pub copied: Vec<Moved>,
}

impl BatchReport {
    fn new(batch: u64) -> Self {
        BatchReport {
            batch,
            moved: Vec::new(),
            failed: Vec::new(),
            kept_dirs: Vec::new(),
            trashed: Vec::new(),
            archives: Vec::new(),
            copied: Vec::new(),
        }
    }
}

/// Un cas que la reprise n'a pas tranché seule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attention {
    pub from: PathBuf,
    pub to: PathBuf,
    pub message: String,
}

/// Bilan d'une reprise après crash.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecoveryReport {
    /// Déplacements interrompus et menés à leur terme.
    pub completed: Vec<Moved>,
    /// Déplacements qui n'avaient pas commencé : le fichier est à sa place d'origine.
    pub not_started: Vec<PathBuf>,
    /// Fichiers introuvables à l'ancien comme au nouvel emplacement (modifiés par ailleurs).
    pub missing: Vec<PathBuf>,
    /// À vérifier par l'utilisateur ; rien n'a été retiré. Si la liste n'est pas vide,
    /// les lots concernés restent ouverts et une nouvelle reprise sera nécessaire.
    pub needs_attention: Vec<Attention>,
}

/// Erreur qui empêche tout le lot.
#[derive(Debug)]
pub enum ExecError {
    Journal(JournalError),
    /// Un lot précédent a été interrompu : appeler `recover` d'abord.
    NeedsRecovery,
    NothingToUndo,
}

impl fmt::Display for ExecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExecError::Journal(error) => error.fmt(f),
            ExecError::NeedsRecovery => {
                f.write_str("Un rangement précédent a été interrompu : relance l'application pour le reprendre.")
            }
            ExecError::NothingToUndo => f.write_str("Aucun rangement à annuler."),
        }
    }
}

impl std::error::Error for ExecError {}

impl From<JournalError> for ExecError {
    fn from(error: JournalError) -> Self {
        ExecError::Journal(error)
    }
}

/// Échec d'un déplacement : le fichier seul, ou tout le lot si le journal lâche.
enum Failure {
    File(MoveError),
    Journal(JournalError),
}

impl From<JournalError> for Failure {
    fn from(error: JournalError) -> Self {
        Failure::Journal(error)
    }
}

impl From<MoveError> for Failure {
    fn from(error: MoveError) -> Self {
        Failure::File(error)
    }
}

/// Lot en cours : journal, règles, numéro, compteur d'intentions.
struct Batch<'a> {
    journal: &'a mut Journal,
    rules: &'a ForbiddenRules,
    root: PathBuf,
    id: u64,
    seq: u32,
}

/// Exécute un lot approuvé par les politiques (`policy::review`). C'est la seule porte
/// d'entrée vers le disque : rien d'autre ne fabrique d'`ApprovedBatch`.
///
/// L'exécuteur revérifie quand même, juste avant d'agir, la racine, les dossiers
/// interdits et l'identité de chaque élément (le disque a pu changer depuis la revue).
pub fn execute(
    journal: &mut Journal,
    rules: &ForbiddenRules,
    trash: &dyn Trash,
    approved: ApprovedBatch,
) -> Result<BatchReport, ExecError> {
    ensure_clean(journal)?;
    let mut batch = Batch::start(journal, rules, approved.root(), Direction::Apply, None)?;
    let mut report = BatchReport::new(batch.id);
    for approved_action in approved.actions() {
        match approved_action.action() {
            Action::Move { from, to, identity } => {
                let result = batch.move_file(from, to, |current| current == identity);
                record_outcome(&mut report, from, result)?;
            }
            Action::Trash { path, identity } => {
                match batch.trash_one(trash, path, identity.as_ref(), approved_action.summary()) {
                    Ok(trashed) => report.trashed.push(trashed),
                    Err(Failure::File(error)) => report.failed.push(Failed {
                        from: path.clone(),
                        error,
                    }),
                    Err(Failure::Journal(error)) => return Err(error.into()),
                }
            }
            Action::Copy {
                from,
                to,
                identity,
                rendered,
            } => match batch.copy_file(trash, from, to, identity, rendered.as_ref()) {
                Ok(copy) => report.copied.push(Moved {
                    from: from.clone(),
                    to: copy,
                }),
                Err(Failure::File(error)) => report.failed.push(Failed {
                    from: from.clone(),
                    error,
                }),
                Err(Failure::Journal(error)) => return Err(error.into()),
            },
            Action::Archive { folder } => {
                match batch.archive_one(trash, folder, approved_action.summary()) {
                    Ok((archive_path, summary, trashed)) => {
                        report
                            .archives
                            .push((folder.clone(), archive_path, summary));
                        match trashed {
                            Ok(item) => report.trashed.push(item),
                            // Archive vérifiée, mais le dossier n'a pas pu partir : les deux restent.
                            Err(error) => report.failed.push(Failed {
                                from: folder.clone(),
                                error,
                            }),
                        }
                    }
                    Err(Failure::File(error)) => report.failed.push(Failed {
                        from: folder.clone(),
                        error,
                    }),
                    Err(Failure::Journal(error)) => return Err(error.into()),
                }
            }
        }
    }
    batch.finish()?;
    Ok(report)
}

/// Annule les déplacements restants du dernier rangement : chaque fichier revient à sa
/// place d'origine (avec « (2) » si elle a été reprise entre-temps), puis les dossiers
/// créés par le rangement sont retirés s'ils sont vides. Une annulation partielle (fichier
/// modifié, crash…) peut être relancée : seuls les fichiers pas encore revenus sont traités.
pub fn undo_last(
    journal: &mut Journal,
    rules: &ForbiddenRules,
    trash: &dyn Trash,
) -> Result<BatchReport, ExecError> {
    ensure_clean(journal)?;
    let state = State::read(journal)?;
    let target = state.last_undoable().ok_or(ExecError::NothingToUndo)?;
    let info = &state.batches[&target];
    let remaining = state.remaining_moves(target);
    let to_restore = state.remaining_trashed(target);
    let copies = state.remaining_copies(target);

    let mut batch = Batch::start(journal, rules, &info.root, Direction::Undo, Some(target))?;
    let mut report = BatchReport::new(batch.id);
    for (original, current, identity) in remaining.into_iter().rev() {
        // Même fichier physique qu'au rangement (l'utilisateur a pu le modifier depuis).
        let result = batch.move_file(&current, &original, |now| now.same_file_as(&identity));
        record_outcome(&mut report, &current, result)?;
    }
    let mut restored_originals: BTreeSet<PathBuf> = BTreeSet::new();
    for (seq, item) in to_restore.into_iter().rev() {
        let from = item
            .in_trash
            .clone()
            .unwrap_or_else(|| item.original.clone());
        match trash.restore(&item) {
            Ok(()) => {
                batch.journal.append(&Record::Restored {
                    batch: batch.id,
                    target_batch: target,
                    target_seq: seq,
                })?;
                restored_originals.insert(item.original.clone());
                report.moved.push(Moved {
                    from,
                    to: item.original.clone(),
                });
            }
            Err(error) => {
                if let RestoreError::Gone(_) = error {
                    // Plus restaurable : on ne bloquera pas les annulations suivantes.
                    batch.journal.append(&Record::RestoreGivenUp {
                        batch: batch.id,
                        target_batch: target,
                        target_seq: seq,
                    })?;
                }
                report.failed.push(Failed {
                    from,
                    error: MoveError::TrashFailed(error.to_string()),
                });
            }
        }
    }
    // Les copies faites par le lot partent à la corbeille, si c'est bien le fichier écrit par
    // l'organisateur, inchangé. Une copie modifiée ou supprimée depuis est laissée telle quelle.
    for (seq, copy, written) in copies.into_iter().rev() {
        match batch.trash_one(trash, &copy, Some(&written), None) {
            Ok(item) => report.trashed.push(item),
            Err(Failure::File(error)) => {
                batch.journal.append(&Record::RestoreGivenUp {
                    batch: batch.id,
                    target_batch: target,
                    target_seq: seq,
                })?;
                report.failed.push(Failed { from: copy, error });
            }
            Err(Failure::Journal(error)) => return Err(error.into()),
        }
    }
    // Une archive n'a plus lieu d'être quand **son** dossier vient d'être restauré : elle part
    // à la corbeille, si c'est bien le fichier créé par le rangement.
    for (folder, archive_path, created) in &info.verified_archives() {
        let ours = fs::symlink_metadata(archive_path).is_ok_and(|meta| {
            created
                .as_ref()
                .is_some_and(|created| FileIdentity::of(&meta).same_file_as(created))
        });
        if restored_originals.contains(folder) && ours {
            match batch.trash_one(trash, archive_path, None, None) {
                Ok(item) => report.trashed.push(item),
                Err(Failure::File(error)) => report.failed.push(Failed {
                    from: archive_path.clone(),
                    error,
                }),
                Err(Failure::Journal(error)) => return Err(error.into()),
            }
        }
    }
    for dir in info.created_dirs.iter().rev() {
        // Un journal modifié à la main ne doit pas faire retirer un dossier ailleurs.
        if batch.check_inside_root(dir).is_err() || rules.check(&dir.to_string_lossy()).is_some() {
            report.kept_dirs.push(dir.clone());
            continue;
        }
        match fs::symlink_metadata(dir) {
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Ok(meta) if meta.is_dir() => {}
            _ => {
                report.kept_dirs.push(dir.clone());
                continue;
            }
        }
        // `remove_dir` ne retire qu'un dossier vide.
        if fs::remove_dir(dir).is_err() {
            report.kept_dirs.push(dir.clone());
        }
    }
    batch.finish()?;
    Ok(report)
}

fn record_outcome(
    report: &mut BatchReport,
    from: &Path,
    result: Result<PathBuf, Failure>,
) -> Result<(), ExecError> {
    match result {
        Ok(to) => report.moved.push(Moved {
            from: from.to_path_buf(),
            to,
        }),
        Err(Failure::File(error)) => report.failed.push(Failed {
            from: from.to_path_buf(),
            error,
        }),
        Err(Failure::Journal(error)) => return Err(error.into()),
    }
    Ok(())
}

/// Bilan d'un mois, **calculé** à partir du journal (SPEC §3.23).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MonthSummary {
    /// « AAAA-MM » (UTC).
    pub month: String,
    pub moved: usize,
    pub trashed: usize,
    pub archived: usize,
    /// Éléments revenus à leur place par une annulation.
    pub undone: usize,
}

/// Bilan mois par mois de tout ce que l'organisateur a fait.
pub fn monthly_summary(journal: &Journal) -> Result<Vec<MonthSummary>, ExecError> {
    let state = State::read(journal)?;
    let mut months: BTreeMap<String, MonthSummary> = BTreeMap::new();
    for batch in state.batches.values() {
        let month = month_of(batch.at_unix);
        let entry = months.entry(month.clone()).or_insert_with(|| MonthSummary {
            month,
            ..MonthSummary::default()
        });
        match batch.direction {
            Some(Direction::Apply) => {
                entry.moved += batch.done.len();
                entry.trashed += batch.trashed.len();
                entry.archived += batch.archive_verified.len();
            }
            Some(Direction::Undo) => entry.undone += batch.done.len(),
            None => {}
        }
    }
    let restored: usize = state.restored.len();
    if let Some(last) = months.values_mut().last() {
        last.undone += restored;
    }
    Ok(months.into_values().rev().collect())
}

/// Oublie tout l'historique (« Effacer mes données »). Refusé tant qu'un lot n'est pas
/// terminé : il faut d'abord le reprendre (`recover`), sinon un fichier interrompu en plein
/// déplacement ne pourrait plus être remis d'aplomb.
pub fn forget_history(journal: &mut Journal) -> Result<(), ExecError> {
    let state = State::read(journal)?;
    if state.batches.values().any(|batch| !batch.finished) {
        return Err(ExecError::NeedsRecovery);
    }
    journal.erase()?;
    Ok(())
}

/// Où se trouve aujourd'hui un élément que l'organisateur a touché.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// Rangé : il est à ce chemin.
    At(PathBuf),
    /// Revenu à sa place d'origine après une annulation.
    BackInPlace,
    /// Mis à la corbeille (restaurable tant qu'elle n'est pas vidée).
    InTrash,
    /// Dossier archivé : son contenu est dans ce `.zip`, vérifié octet par octet.
    Archived(PathBuf),
}

/// Trace d'un élément, reconstituée à partir du journal (SPEC §3.23 : rien n'est estimé).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Whereabout {
    /// Chemin où l'élément était avant le premier passage de l'organisateur.
    pub original: PathBuf,
    pub place: Place,
    /// Date de la dernière opération sur cet élément (secondes Unix).
    pub at_unix: u64,
    /// Vrai si le chemin annoncé existe encore sur le disque à l'instant de la lecture.
    pub still_there: bool,
}

/// Où sont passés les fichiers : pour chaque élément touché, sa place actuelle, du plus
/// récent au plus ancien. Lecture seule ; le disque n'est consulté que pour `still_there`.
pub fn whereabouts(journal: &Journal) -> Result<Vec<Whereabout>, ExecError> {
    let state = State::read(journal)?;
    // Chemin actuel → (chemin d'origine, place, date).
    let mut tracks: BTreeMap<PathBuf, (PathBuf, Place, u64)> = BTreeMap::new();
    for (batch_id, batch) in &state.batches {
        let at = batch.at_unix;
        for (from, to, _) in batch.done_moves() {
            let original = tracks.remove(&from).map_or_else(|| from.clone(), |t| t.0);
            let place = if to == original {
                Place::BackInPlace
            } else {
                Place::At(to.clone())
            };
            tracks.insert(to, (original, place, at));
        }
        for (seq, item) in &batch.trashed {
            let original = tracks
                .remove(&item.original)
                .map_or_else(|| item.original.clone(), |t| t.0);
            let place = if state.restored.contains(&(*batch_id, *seq))
                && fs::symlink_metadata(&item.original).is_ok()
            {
                Place::BackInPlace
            } else {
                Place::InTrash
            };
            tracks.insert(item.original.clone(), (original, place, at));
        }
        for (folder, archive, _) in batch.verified_archives() {
            let original = tracks
                .remove(&folder)
                .map_or_else(|| folder.clone(), |t| t.0);
            tracks.insert(archive.clone(), (original, Place::Archived(archive), at));
        }
    }
    let mut out: Vec<Whereabout> = tracks
        .into_values()
        .map(|(original, place, at_unix)| {
            let still_there = match &place {
                Place::At(path) | Place::Archived(path) => fs::symlink_metadata(path).is_ok(),
                Place::BackInPlace => fs::symlink_metadata(&original).is_ok(),
                Place::InTrash => false,
            };
            Whereabout {
                original,
                place,
                at_unix,
                still_there,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.at_unix
            .cmp(&a.at_unix)
            .then_with(|| a.original.cmp(&b.original))
    });
    Ok(out)
}

/// « AAAA-MM » d'une date Unix (UTC).
fn month_of(at_unix: u64) -> String {
    civil_date(at_unix)[..7].to_owned()
}

/// « AAAA-MM-JJ » d'une date Unix (UTC), sans dépendance de calendrier.
pub fn civil_date(at_unix: u64) -> String {
    let days = i64::try_from(at_unix / 86_400).unwrap_or(0);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Termine les déplacements interrompus par un crash, d'après le journal et l'état du disque.
///
/// Ne supprime jamais un fichier. Le seul nom retiré est l'ancien nom d'un fichier qui a
/// déjà son nouveau nom, et seulement quand l'inode prouve qu'il s'agit du même fichier.
pub fn recover(journal: &mut Journal, trash: &dyn Trash) -> Result<RecoveryReport, ExecError> {
    let state = State::read(journal)?;
    let mut report = RecoveryReport::default();
    let mut still_open: BTreeSet<u64> = BTreeSet::new();
    recover_trash(journal, &state, &mut report)?;
    recover_archives(journal, &state, trash, &mut report)?;
    recover_copies(journal, &state, trash, &mut report)?;
    for pending in state.pending_intents() {
        let done = Record::Done {
            batch: pending.batch,
            seq: pending.seq,
        };
        let abandoned = Record::Abandoned {
            batch: pending.batch,
            seq: pending.seq,
        };
        let moved = Moved {
            from: pending.from.clone(),
            to: pending.to.clone(),
        };
        let from = fs::symlink_metadata(&pending.from)
            .ok()
            .map(|m| FileIdentity::of(&m));
        let to = fs::symlink_metadata(&pending.to)
            .ok()
            .map(|m| FileIdentity::of(&m));
        let outcome = match (from, to) {
            (Some(from), Some(to)) => match (from.inode, to.inode) {
                // Le lien était fait, pas le retrait de l'ancien nom.
                (Some(a), Some(b)) if a == b && to.same_file_as(&pending.identity) => {
                    match fs::remove_file(&pending.from) {
                        Ok(()) => {
                            report.completed.push(moved);
                            done
                        }
                        Err(error) => {
                            report.needs_attention.push(Attention {
                                from: pending.from.clone(),
                                to: pending.to.clone(),
                                message: format!("ancien nom impossible à retirer : {error}"),
                            });
                            still_open.insert(pending.batch);
                            continue;
                        }
                    }
                }
                // Déplacement fini, puis un autre fichier a pris l'ancien nom.
                (Some(_), Some(b)) if Some(b) == pending.identity.inode => {
                    report.completed.push(moved);
                    done
                }
                (Some(_), Some(_)) => {
                    report.not_started.push(pending.from.clone());
                    abandoned
                }
                // Sans inode, impossible de distinguer « notre lien » d'un doublon qui
                // existait déjà : on ne retire rien et on le signale.
                _ if to.same_file_as(&pending.identity) => {
                    report.needs_attention.push(Attention {
                        from: pending.from.clone(),
                        to: pending.to.clone(),
                        message: "deux exemplaires identiques : vérifier et en garder un".into(),
                    });
                    abandoned
                }
                _ => {
                    report.not_started.push(pending.from.clone());
                    abandoned
                }
            },
            (Some(_), None) => {
                report.not_started.push(pending.from.clone());
                abandoned
            }
            (None, Some(to)) if to.same_file_as(&pending.identity) => {
                report.completed.push(moved);
                done
            }
            (None, _) => {
                report.missing.push(pending.from.clone());
                abandoned
            }
        };
        journal.append(&outcome)?;
    }
    for batch in State::read(journal)?.unfinished_batches() {
        if !still_open.contains(&batch) {
            journal.append(&Record::BatchFinished { batch })?;
        }
    }
    Ok(report)
}

/// Mises à la corbeille interrompues : l'élément est-il encore là ?
fn recover_trash(
    journal: &mut Journal,
    state: &State,
    report: &mut RecoveryReport,
) -> Result<(), JournalError> {
    for (batch, seq, path, identity) in state.pending_trash() {
        if fs::symlink_metadata(&path).is_ok() {
            report.not_started.push(path);
            journal.append(&Record::Abandoned { batch, seq })?;
        } else {
            // Parti à la corbeille juste avant le crash, sans que l'OS ait dit où : on
            // l'inscrit, mais seule une restauration à la main est sûre.
            let item = TrashedItem {
                original: path.clone(),
                in_trash: None,
                os_id: None,
                identity,
                at_unix: 0,
            };
            report.needs_attention.push(Attention {
                from: path.clone(),
                to: path,
                message: "mis à la corbeille juste avant l'interruption : à restaurer à la \
                          main depuis la corbeille si besoin"
                    .into(),
            });
            journal.append(&Record::Trashed { batch, seq, item })?;
        }
    }
    Ok(())
}

/// Archivages interrompus avant la fin de la vérification : l'archive, peut-être incomplète,
/// part à la corbeille ; le dossier d'origine n'a pas été touché.
fn recover_archives(
    journal: &mut Journal,
    state: &State,
    trash: &dyn Trash,
    report: &mut RecoveryReport,
) -> Result<(), JournalError> {
    for (batch, seq, folder, archive_path, created) in state.pending_archives() {
        let current = fs::symlink_metadata(&archive_path)
            .ok()
            .map(|meta| FileIdentity::of(&meta));
        // On ne jette que le fichier que l'organisateur a lui-même créé (identité notée).
        let ours = matches!(
            (&current, &created),
            (Some(now), Some(created)) if now.same_file_as(created)
        );
        if ours {
            let message = match trash.trash(&archive_path) {
                Ok(_) => "archive incomplète mise à la corbeille".to_owned(),
                Err(error) => format!("archive peut-être incomplète, à vérifier : {error}"),
            };
            report.needs_attention.push(Attention {
                from: folder.clone(),
                to: archive_path,
                message,
            });
        }
        report.not_started.push(folder);
        journal.append(&Record::Abandoned { batch, seq })?;
    }
    Ok(())
}

/// Copies interrompues avant d'être relues : la copie, peut-être incomplète, part à la
/// corbeille si c'est bien le fichier créé par l'organisateur ; l'original n'a pas été touché.
fn recover_copies(
    journal: &mut Journal,
    state: &State,
    trash: &dyn Trash,
    report: &mut RecoveryReport,
) -> Result<(), JournalError> {
    for (batch, seq, from, copy, created) in state.pending_copies() {
        let current = fs::symlink_metadata(&copy)
            .ok()
            .map(|meta| FileIdentity::of(&meta));
        let ours = matches!(
            (&current, &created),
            (Some(now), Some(created)) if now.same_file_as(created)
        );
        if ours {
            let message = match trash.trash(&copy) {
                Ok(_) => "copie incomplète mise à la corbeille".to_owned(),
                Err(error) => format!("copie peut-être incomplète, à vérifier : {error}"),
            };
            report.needs_attention.push(Attention {
                from: from.clone(),
                to: copy,
                message,
            });
        }
        report.not_started.push(from);
        journal.append(&Record::Abandoned { batch, seq })?;
    }
    Ok(())
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

fn ensure_clean(journal: &Journal) -> Result<(), ExecError> {
    let state = State::read(journal)?;
    if state.pending_intents().next().is_some()
        || !state.pending_trash().is_empty()
        || !state.pending_archives().is_empty()
        || !state.pending_copies().is_empty()
        || !state.unfinished_batches().is_empty()
    {
        return Err(ExecError::NeedsRecovery);
    }
    Ok(())
}

impl<'a> Batch<'a> {
    fn start(
        journal: &'a mut Journal,
        rules: &'a ForbiddenRules,
        root: &Path,
        direction: Direction,
        undoes: Option<u64>,
    ) -> Result<Self, JournalError> {
        let id = journal.next_batch()?;
        let at_unix = now_unix();
        journal.append(&Record::BatchStarted {
            batch: id,
            root: root.to_path_buf(),
            direction,
            undoes,
            at_unix,
        })?;
        Ok(Batch {
            journal,
            rules,
            root: root.to_path_buf(),
            id,
            seq: 0,
        })
    }

    fn finish(self) -> Result<(), JournalError> {
        self.journal
            .append(&Record::BatchFinished { batch: self.id })
    }

    /// Déplace `from` vers `to` (ou `to (2)`…), si `expected` accepte l'identité actuelle.
    fn move_file(
        &mut self,
        from: &Path,
        to: &Path,
        expected: impl Fn(&FileIdentity) -> bool,
    ) -> Result<PathBuf, Failure> {
        if from.to_str().is_none() || to.to_str().is_none() {
            return Err(MoveError::NotUtf8.into());
        }
        self.check_inside_root(from)?;
        self.check_inside_root(to)?;
        self.check_real_parents(from)?;
        if let Some(reason) = self.rules.check(&from.to_string_lossy()) {
            return Err(MoveError::ForbiddenSource(reason).into());
        }
        if let Some(reason) = self.rules.check(&to.to_string_lossy()) {
            return Err(MoveError::ForbiddenDestination(reason).into());
        }
        let meta = fs::symlink_metadata(from).map_err(|error| match error.kind() {
            ErrorKind::NotFound => MoveError::SourceMissing,
            _ => MoveError::Io(error.to_string()),
        })?;
        let identity = FileIdentity::of(&meta);
        if !meta.is_file() || !expected(&identity) {
            return Err(MoveError::SourceChanged.into());
        }
        // Sous Windows, l'attribut lecture seule empêche de retirer l'ancien nom.
        if cfg!(windows) && meta.permissions().readonly() {
            return Err(MoveError::ReadOnly.into());
        }
        self.ensure_parent(to)?;

        for n in 1..=MAX_NUMBERED_NAMES {
            let candidate = numbered(to, n);
            if let Some(reason) = self.rules.check(&candidate.to_string_lossy()) {
                return Err(MoveError::ForbiddenDestination(reason).into());
            }
            self.seq += 1;
            let seq = self.seq;
            self.journal.append(&Record::Intent {
                batch: self.id,
                seq,
                from: from.to_path_buf(),
                to: candidate.clone(),
                identity: identity.clone(),
            })?;
            if let Err(error) = fs::hard_link(from, &candidate) {
                self.journal.append(&Record::Abandoned {
                    batch: self.id,
                    seq,
                })?;
                if error.kind() == ErrorKind::AlreadyExists {
                    continue;
                }
                return Err(MoveError::CannotLink(error.to_string()).into());
            }
            crash_point("after_link");
            return self.finish_move(from, &candidate, &identity, seq);
        }
        Err(MoveError::TooManyNameConflicts.into())
    }

    /// Après le lien : vérifie que c'est bien le fichier contrôlé, puis retire l'ancien nom.
    fn finish_move(
        &mut self,
        from: &Path,
        candidate: &Path,
        identity: &FileIdentity,
        seq: u32,
    ) -> Result<PathBuf, Failure> {
        let linked = fs::symlink_metadata(candidate).map(|m| FileIdentity::of(&m));
        let linked_is_ours = match &linked {
            Ok(linked) => linked.inode.is_none() || linked.inode == identity.inode,
            Err(_) => false,
        };
        if !linked_is_ours {
            // La source a été remplacée entre le contrôle et le lien : on défait le lien
            // (le fichier remplaçant garde son nom d'origine).
            return match fs::remove_file(candidate) {
                Ok(()) => {
                    self.journal.append(&Record::Abandoned {
                        batch: self.id,
                        seq,
                    })?;
                    Err(MoveError::SourceChanged.into())
                }
                Err(error) => Err(MoveError::Interrupted(error.to_string()).into()),
            };
        }
        // Un éditeur a pu remplacer le fichier depuis le lien (enregistrement atomique) :
        // l'ancien nom désigne alors un autre fichier, qu'on laisse en place.
        let still_same = fs::symlink_metadata(from)
            .map(|m| {
                let now = FileIdentity::of(&m);
                now.inode.is_none() || now.inode == identity.inode
            })
            .unwrap_or(false);
        if still_same {
            if let Err(error) = fs::remove_file(from) {
                return match fs::remove_file(candidate) {
                    // Retour à l'état de départ : un seul nom, l'ancien.
                    Ok(()) => {
                        self.journal.append(&Record::Abandoned {
                            batch: self.id,
                            seq,
                        })?;
                        Err(MoveError::Io(error.to_string()).into())
                    }
                    // Deux noms pour un même fichier : l'intention reste ouverte, `recover`
                    // finira le travail. Rien n'est perdu.
                    Err(_) => Err(MoveError::Interrupted(error.to_string()).into()),
                };
            }
            crash_point("after_unlink");
        }
        self.journal.append(&Record::Done {
            batch: self.id,
            seq,
        })?;
        Ok(candidate.to_path_buf())
    }

    /// Met `path` à la corbeille après les mêmes contrôles qu'un déplacement.
    fn trash_one(
        &mut self,
        trash: &dyn Trash,
        path: &Path,
        identity: Option<&FileIdentity>,
        summary: Option<&ContentSummary>,
    ) -> Result<TrashedItem, Failure> {
        if path.to_str().is_none() {
            return Err(MoveError::NotUtf8.into());
        }
        self.check_inside_root(path)?;
        self.check_real_parents(path)?;
        // Le contenu doit être exactement celui que la revue a jugé.
        if let Some(expected) = summary
            && ContentSummary::measure(path).ok().as_ref() != Some(expected)
        {
            return Err(MoveError::SourceChanged.into());
        }
        if let Some(reason) = self.rules.check(&path.to_string_lossy()) {
            return Err(MoveError::ForbiddenSource(reason).into());
        }
        let meta = fs::symlink_metadata(path).map_err(|error| match error.kind() {
            ErrorKind::NotFound => MoveError::SourceMissing,
            _ => MoveError::Io(error.to_string()),
        })?;
        let current = FileIdentity::of(&meta);
        if meta.is_dir() {
            // Un dossier change de date dès qu'on y touche : seul l'inode le désigne.
            if identity.is_some_and(|expected| expected.inode != current.inode) {
                return Err(MoveError::SourceChanged.into());
            }
            forbidden_inside(path, self.rules)?;
        } else if !meta.is_file() || identity.is_some_and(|expected| expected != &current) {
            return Err(MoveError::SourceChanged.into());
        }
        self.seq += 1;
        let seq = self.seq;
        self.journal.append(&Record::TrashIntent {
            batch: self.id,
            seq,
            path: path.to_path_buf(),
            identity: Some(current.clone()),
        })?;
        match trash.trash(path) {
            Ok(mut item) => {
                item.identity = Some(current);
                crash_point("after_trash");
                self.journal.append(&Record::Trashed {
                    batch: self.id,
                    seq,
                    item: item.clone(),
                })?;
                Ok(item)
            }
            Err(error) if fs::symlink_metadata(path).is_ok() => {
                self.journal.append(&Record::Abandoned {
                    batch: self.id,
                    seq,
                })?;
                Err(MoveError::TrashFailed(error).into())
            }
            // Erreur annoncée mais l'élément n'est plus là : `recover` tranchera.
            Err(error) => Err(MoveError::Interrupted(error).into()),
        }
    }

    /// Écrit et vérifie l'archive de `folder`, puis met le dossier à la corbeille.
    fn archive_one(
        &mut self,
        trash: &dyn Trash,
        folder: &Path,
        summary: Option<&ContentSummary>,
    ) -> Result<(PathBuf, ArchiveSummary, Result<TrashedItem, MoveError>), Failure> {
        let name = folder
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or(MoveError::NotUtf8)?
            .to_owned();
        self.check_inside_root(folder)?;
        self.check_real_parents(folder)?;
        if let Some(reason) = self.rules.check(&folder.to_string_lossy()) {
            return Err(MoveError::ForbiddenSource(reason).into());
        }
        check_real_dir(folder).map_err(|_| MoveError::SourceChanged)?;
        if let Some(expected) = summary
            && ContentSummary::measure(folder).ok().as_ref() != Some(expected)
        {
            return Err(MoveError::SourceChanged.into());
        }
        forbidden_inside(folder, self.rules)?;
        archive::check_archivable(folder).map_err(|error| MoveError::Archive(error.to_string()))?;
        let base = folder.with_file_name(format!("{name}.zip"));

        for n in 1..=MAX_NUMBERED_NAMES {
            let candidate = numbered(&base, n);
            if let Some(reason) = self.rules.check(&candidate.to_string_lossy()) {
                return Err(MoveError::ForbiddenDestination(reason).into());
            }
            self.seq += 1;
            let seq = self.seq;
            self.journal.append(&Record::ArchiveIntent {
                batch: self.id,
                seq,
                folder: folder.to_path_buf(),
                archive: candidate.clone(),
            })?;
            let file = match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&candidate)
            {
                Ok(file) => file,
                Err(error) => {
                    self.journal.append(&Record::Abandoned {
                        batch: self.id,
                        seq,
                    })?;
                    if error.kind() == ErrorKind::AlreadyExists {
                        continue;
                    }
                    return Err(MoveError::Archive(error.to_string()).into());
                }
            };
            let created = file
                .metadata()
                .map(|meta| FileIdentity::of(&meta))
                .map_err(|error| MoveError::Archive(error.to_string()))?;
            self.journal.append(&Record::ArchiveCreated {
                batch: self.id,
                seq,
                identity: created,
            })?;
            crash_point("archive_created");
            return match archive::write_and_verify(folder, file, &candidate) {
                Ok(summary) => {
                    self.journal.append(&Record::ArchiveVerified {
                        batch: self.id,
                        seq,
                    })?;
                    let folder_identity = fs::symlink_metadata(folder)
                        .map(|meta| FileIdentity::of(&meta))
                        .ok();
                    let trashed =
                        match self.trash_one(trash, folder, folder_identity.as_ref(), None) {
                            Ok(item) => Ok(item),
                            Err(Failure::File(error)) => Err(error),
                            Err(Failure::Journal(error)) => return Err(Failure::Journal(error)),
                        };
                    Ok((candidate, summary, trashed))
                }
                Err(error) => {
                    // Archive non conforme : elle part à la corbeille (jamais annulable), le
                    // dossier reste intact.
                    let cleanup = match trash.trash(&candidate) {
                        Ok(_) => String::new(),
                        Err(trash_error) => {
                            format!(" ; archive non conforme laissée sur place : {trash_error}")
                        }
                    };
                    self.journal.append(&Record::Abandoned {
                        batch: self.id,
                        seq,
                    })?;
                    Err(MoveError::Archive(format!("{error}{cleanup}")).into())
                }
            };
        }
        Err(MoveError::TooManyNameConflicts.into())
    }

    /// Copie `from` vers `to` (ou `to (2)`…) : création exclusive, jamais par-dessus un
    /// fichier ; le contenu est relu et comparé octet par octet. L'original n'est pas touché.
    fn copy_file(
        &mut self,
        trash: &dyn Trash,
        from: &Path,
        to: &Path,
        expected: &FileIdentity,
        rendered: Option<&crate::policy::Rendered>,
    ) -> Result<PathBuf, Failure> {
        if from.to_str().is_none() || to.to_str().is_none() {
            return Err(MoveError::NotUtf8.into());
        }
        self.check_inside_root(from)?;
        self.check_inside_root(to)?;
        self.check_real_parents(from)?;
        if let Some(reason) = self.rules.check(&from.to_string_lossy()) {
            return Err(MoveError::ForbiddenSource(reason).into());
        }
        if let Some(reason) = self.rules.check(&to.to_string_lossy()) {
            return Err(MoveError::ForbiddenDestination(reason).into());
        }
        let meta = fs::symlink_metadata(from).map_err(|error| match error.kind() {
            ErrorKind::NotFound => MoveError::SourceMissing,
            _ => MoveError::Io(error.to_string()),
        })?;
        if !meta.is_file() || &FileIdentity::of(&meta) != expected {
            return Err(MoveError::SourceChanged.into());
        }
        self.ensure_parent(to)?;

        for n in 1..=MAX_NUMBERED_NAMES {
            let candidate = numbered(to, n);
            if let Some(reason) = self.rules.check(&candidate.to_string_lossy()) {
                return Err(MoveError::ForbiddenDestination(reason).into());
            }
            self.seq += 1;
            let seq = self.seq;
            self.journal.append(&Record::CopyIntent {
                batch: self.id,
                seq,
                from: from.to_path_buf(),
                to: candidate.clone(),
            })?;
            let mut file = match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&candidate)
            {
                Ok(file) => file,
                Err(error) => {
                    self.journal.append(&Record::Abandoned {
                        batch: self.id,
                        seq,
                    })?;
                    if error.kind() == ErrorKind::AlreadyExists {
                        continue;
                    }
                    return Err(MoveError::Io(error.to_string()).into());
                }
            };
            let created = file
                .metadata()
                .map(|meta| FileIdentity::of(&meta))
                .map_err(|error| MoveError::Io(error.to_string()))?;
            self.journal.append(&Record::CopyCreated {
                batch: self.id,
                seq,
                identity: created,
            })?;
            crash_point("copy_created");
            // Copie à l'identique, ou contenu préparé ; relue dans les deux cas.
            let filled = match rendered {
                None => fs::File::open(from)
                    .and_then(|mut source| std::io::copy(&mut source, &mut file))
                    .and_then(|_| file.sync_all())
                    .and_then(|()| crate::analysis::same_bytes(from, &candidate)),
                Some(content) => {
                    use std::io::Write;
                    file.write_all(&content.0)
                        .and_then(|()| file.sync_all())
                        .and_then(|()| fs::read(&candidate))
                        .map(|written| *written == *content.0)
                }
            };
            let written = filled.and_then(|same| {
                if same {
                    fs::symlink_metadata(&candidate).map(|meta| FileIdentity::of(&meta))
                } else {
                    Err(std::io::Error::other(if rendered.is_some() {
                        "le fichier relu diffère du document préparé"
                    } else {
                        "la copie relue diffère de l'original"
                    }))
                }
            });
            return match written {
                Ok(identity) => {
                    self.journal.append(&Record::CopyVerified {
                        batch: self.id,
                        seq,
                        identity,
                    })?;
                    Ok(candidate)
                }
                Err(error) => {
                    // Copie non conforme : elle part à la corbeille, l'original reste intact.
                    let cleanup = match trash.trash(&candidate) {
                        Ok(_) => String::new(),
                        Err(trash_error) => {
                            format!(" ; copie incomplète laissée sur place : {trash_error}")
                        }
                    };
                    self.journal.append(&Record::Abandoned {
                        batch: self.id,
                        seq,
                    })?;
                    Err(MoveError::Io(format!("copie impossible : {error}{cleanup}")).into())
                }
            };
        }
        Err(MoveError::TooManyNameConflicts.into())
    }

    /// Chaque dossier entre la racine et `path` doit être un vrai dossier (pas un lien).
    fn check_real_parents(&self, path: &Path) -> Result<(), MoveError> {
        for ancestor in path
            .ancestors()
            .skip(1)
            .take_while(|a| a.starts_with(&self.root))
        {
            check_real_dir(ancestor).map_err(|_| MoveError::OutsideRoot(path.to_path_buf()))?;
        }
        Ok(())
    }

    /// `path` doit être sous la racine du lot, sans `..` ni composant spécial après elle.
    fn check_inside_root(&self, path: &Path) -> Result<(), MoveError> {
        let relative = path
            .strip_prefix(&self.root)
            .map_err(|_| MoveError::OutsideRoot(path.to_path_buf()))?;
        if relative
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
        {
            Ok(())
        } else {
            Err(MoveError::OutsideRoot(path.to_path_buf()))
        }
    }

    /// Crée, sous la racine du lot, les dossiers manquants jusqu'au parent de `to`, en
    /// refusant tout ce qui n'est pas un vrai dossier (lien, fichier…).
    fn ensure_parent(&mut self, to: &Path) -> Result<(), Failure> {
        let parent = to.parent().unwrap_or(to);
        let relative = parent
            .strip_prefix(&self.root)
            .map_err(|_| MoveError::OutsideRoot(parent.to_path_buf()))?
            .to_path_buf();
        let mut current = self.root.clone();
        check_real_dir(&current)?;
        for component in relative.components() {
            current.push(component);
            match fs::symlink_metadata(&current) {
                Ok(_) => check_real_dir(&current)?,
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    self.journal.append(&Record::DirCreated {
                        batch: self.id,
                        path: current.clone(),
                    })?;
                    match fs::create_dir(&current) {
                        Ok(()) => {}
                        // Créé entre-temps par quelqu'un d'autre : on vérifie sa nature.
                        // (L'annulation ne le retirera que s'il est vide.)
                        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                            check_real_dir(&current)?;
                        }
                        Err(error) => return Err(MoveError::Io(error.to_string()).into()),
                    }
                }
                Err(error) => return Err(MoveError::Io(error.to_string()).into()),
            }
        }
        Ok(())
    }
}

/// Un dossier à archiver ou à jeter ne doit contenir aucune zone interdite. Les fichiers
/// cachés (`.DS_Store`…) et les liens symboliques n'empêchent pas la corbeille.
fn forbidden_inside(dir: &Path, rules: &ForbiddenRules) -> Result<(), MoveError> {
    let report = match scan::scan(dir, rules, Depth::Recursive) {
        Ok(report) => report,
        Err(ScanError::ForbiddenRoot { root, reason }) => {
            return Err(MoveError::ForbiddenContent(root, reason));
        }
        Err(error) => return Err(MoveError::Io(error.to_string())),
    };
    for skipped in &report.skipped {
        let refused = match &skipped.reason {
            // Un fichier caché (`.DS_Store`) passe ; un dossier caché peut cacher un dépôt,
            // des clés (`.ssh`)… : refusé.
            SkipReason::Forbidden(ForbiddenReason::Hidden) => fs::symlink_metadata(&skipped.path)
                .is_ok_and(|meta| meta.is_dir())
                .then_some(ForbiddenReason::Hidden),
            SkipReason::Forbidden(reason) => Some(*reason),
            // Contenu illisible : impossible de garantir qu'il n'y a rien d'interdit dedans.
            SkipReason::Unreadable(_) => Some(ForbiddenReason::Unresolved),
            SkipReason::SymbolicLink | SkipReason::NotARegularFile => None,
        };
        if let Some(reason) = refused {
            return Err(MoveError::ForbiddenContent(skipped.path.clone(), reason));
        }
    }
    Ok(())
}

fn check_real_dir(path: &Path) -> Result<(), MoveError> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => Ok(()),
        Ok(_) => Err(MoveError::DestinationUnusable(path.to_path_buf())),
        Err(error) => Err(MoveError::Io(error.to_string())),
    }
}

/// `facture.pdf` → `facture (n).pdf` (n ≥ 2) ; n = 1 rend le nom tel quel.
fn numbered(path: &Path, n: u32) -> PathBuf {
    if n == 1 {
        return path.to_path_buf();
    }
    let stem = path
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let name = match path.extension() {
        Some(extension) => format!("{stem} ({n}).{}", extension.to_string_lossy()),
        None => format!("{stem} ({n})"),
    };
    path.with_file_name(name)
}

/// Point d'arrêt brutal pour les tests de crash (feature `crash-test` uniquement) :
/// `ORGANIZER_CRASH_AT=after_link:2` tue le processus au 2ᵉ passage par `after_link`.
#[cfg(feature = "crash-test")]
fn crash_point(name: &str) {
    use std::sync::atomic::{AtomicU32, Ordering};
    static PASSES: AtomicU32 = AtomicU32::new(0);
    let Ok(spec) = std::env::var("ORGANIZER_CRASH_AT") else {
        return;
    };
    let Some((point, count)) = spec.split_once(':') else {
        return;
    };
    if point == name && count.parse::<u32>().ok() == Some(PASSES.fetch_add(1, Ordering::SeqCst) + 1)
    {
        std::process::abort();
    }
}

#[cfg(not(feature = "crash-test"))]
fn crash_point(_name: &str) {}

/// Une intention sans issue dans le journal.
struct Pending {
    batch: u64,
    seq: u32,
    from: PathBuf,
    to: PathBuf,
    identity: FileIdentity,
}

#[derive(Default)]
struct BatchState {
    root: PathBuf,
    at_unix: u64,
    direction: Option<Direction>,
    undoes: Option<u64>,
    finished: bool,
    created_dirs: Vec<PathBuf>,
    intents: BTreeMap<u32, (PathBuf, PathBuf, FileIdentity)>,
    done: Vec<u32>,
    abandoned: Vec<u32>,
    trash_intents: BTreeMap<u32, (PathBuf, Option<FileIdentity>)>,
    trashed: BTreeMap<u32, TrashedItem>,
    archive_intents: BTreeMap<u32, (PathBuf, PathBuf)>,
    archive_created: BTreeMap<u32, FileIdentity>,
    archive_verified: Vec<u32>,
    copy_intents: BTreeMap<u32, (PathBuf, PathBuf)>,
    copy_created: BTreeMap<u32, FileIdentity>,
    copy_verified: BTreeMap<u32, FileIdentity>,
}

impl BatchState {
    /// (source, destination, identité) des déplacements réussis, dans l'ordre.
    fn done_moves(&self) -> Vec<(PathBuf, PathBuf, FileIdentity)> {
        self.done
            .iter()
            .filter_map(|seq| self.intents.get(seq).cloned())
            .collect()
    }

    /// (dossier, archive, identité à la création) des archives écrites et vérifiées.
    fn verified_archives(&self) -> Vec<(PathBuf, PathBuf, Option<FileIdentity>)> {
        self.archive_verified
            .iter()
            .filter_map(|seq| {
                let (folder, archive) = self.archive_intents.get(seq)?.clone();
                Some((folder, archive, self.archive_created.get(seq).cloned()))
            })
            .collect()
    }
}

/// État reconstitué à partir du journal.
struct State {
    batches: BTreeMap<u64, BatchState>,
    /// (lot, numéro) des éléments sortis de la corbeille par une annulation.
    restored: BTreeSet<(u64, u32)>,
}

impl State {
    fn read(journal: &Journal) -> Result<Self, JournalError> {
        let mut batches: BTreeMap<u64, BatchState> = BTreeMap::new();
        let mut restored: BTreeSet<(u64, u32)> = BTreeSet::new();
        for record in journal.records()? {
            match record {
                Record::BatchStarted {
                    batch,
                    root,
                    direction,
                    undoes,
                    at_unix,
                } => {
                    let state = batches.entry(batch).or_default();
                    state.root = root;
                    state.direction = Some(direction);
                    state.undoes = undoes;
                    state.at_unix = at_unix;
                }
                Record::DirCreated { batch, path } => {
                    batches.entry(batch).or_default().created_dirs.push(path);
                }
                Record::Intent {
                    batch,
                    seq,
                    from,
                    to,
                    identity,
                } => {
                    batches
                        .entry(batch)
                        .or_default()
                        .intents
                        .insert(seq, (from, to, identity));
                }
                Record::Done { batch, seq } => batches.entry(batch).or_default().done.push(seq),
                Record::Abandoned { batch, seq } => {
                    batches.entry(batch).or_default().abandoned.push(seq);
                }
                Record::BatchFinished { batch } => {
                    batches.entry(batch).or_default().finished = true;
                }
                Record::TrashIntent {
                    batch,
                    seq,
                    path,
                    identity,
                } => {
                    batches
                        .entry(batch)
                        .or_default()
                        .trash_intents
                        .insert(seq, (path, identity));
                }
                Record::Trashed { batch, seq, item } => {
                    batches.entry(batch).or_default().trashed.insert(seq, item);
                }
                Record::Restored {
                    target_batch,
                    target_seq,
                    ..
                }
                | Record::RestoreGivenUp {
                    target_batch,
                    target_seq,
                    ..
                } => {
                    restored.insert((target_batch, target_seq));
                }
                Record::ArchiveCreated {
                    batch,
                    seq,
                    identity,
                } => {
                    batches
                        .entry(batch)
                        .or_default()
                        .archive_created
                        .insert(seq, identity);
                }
                Record::ArchiveIntent {
                    batch,
                    seq,
                    folder,
                    archive,
                } => {
                    batches
                        .entry(batch)
                        .or_default()
                        .archive_intents
                        .insert(seq, (folder, archive));
                }
                Record::ArchiveVerified { batch, seq } => {
                    batches.entry(batch).or_default().archive_verified.push(seq);
                }
                Record::CopyIntent {
                    batch,
                    seq,
                    from,
                    to,
                } => {
                    batches
                        .entry(batch)
                        .or_default()
                        .copy_intents
                        .insert(seq, (from, to));
                }
                Record::CopyCreated {
                    batch,
                    seq,
                    identity,
                } => {
                    batches
                        .entry(batch)
                        .or_default()
                        .copy_created
                        .insert(seq, identity);
                }
                Record::CopyVerified {
                    batch,
                    seq,
                    identity,
                } => {
                    batches
                        .entry(batch)
                        .or_default()
                        .copy_verified
                        .insert(seq, identity);
                }
            }
        }
        Ok(State { batches, restored })
    }

    fn pending_intents(&self) -> impl Iterator<Item = Pending> + '_ {
        self.batches.iter().flat_map(|(batch, state)| {
            state
                .intents
                .iter()
                .filter(|(seq, _)| !state.done.contains(seq) && !state.abandoned.contains(seq))
                .map(|(seq, (from, to, identity))| Pending {
                    batch: *batch,
                    seq: *seq,
                    from: from.clone(),
                    to: to.clone(),
                    identity: identity.clone(),
                })
        })
    }

    /// (lot, numéro, chemin, identité) des mises à la corbeille sans issue.
    fn pending_trash(&self) -> Vec<(u64, u32, PathBuf, Option<FileIdentity>)> {
        self.batches
            .iter()
            .flat_map(|(batch, state)| {
                state
                    .trash_intents
                    .iter()
                    .filter(|(seq, _)| {
                        !state.trashed.contains_key(seq) && !state.abandoned.contains(seq)
                    })
                    .map(|(seq, (path, identity))| (*batch, *seq, path.clone(), identity.clone()))
            })
            .collect()
    }

    /// (lot, numéro, dossier, archive, identité à la création) des archivages ni vérifiés
    /// ni abandonnés.
    fn pending_archives(&self) -> Vec<(u64, u32, PathBuf, PathBuf, Option<FileIdentity>)> {
        self.batches
            .iter()
            .flat_map(|(batch, state)| {
                state
                    .archive_intents
                    .iter()
                    .filter(|(seq, _)| {
                        !state.archive_verified.contains(seq) && !state.abandoned.contains(seq)
                    })
                    .map(|(seq, (folder, archive))| {
                        let created = state.archive_created.get(seq).cloned();
                        (*batch, *seq, folder.clone(), archive.clone(), created)
                    })
            })
            .collect()
    }

    /// (lot, numéro, original, copie, identité à la création) des copies ni relues ni
    /// abandonnées.
    fn pending_copies(&self) -> Vec<(u64, u32, PathBuf, PathBuf, Option<FileIdentity>)> {
        self.batches
            .iter()
            .flat_map(|(batch, state)| {
                state
                    .copy_intents
                    .iter()
                    .filter(|(seq, _)| {
                        !state.copy_verified.contains_key(seq) && !state.abandoned.contains(seq)
                    })
                    .map(|(seq, (from, copy))| {
                        let created = state.copy_created.get(seq).cloned();
                        (*batch, *seq, from.clone(), copy.clone(), created)
                    })
            })
            .collect()
    }

    /// Copies faites par `target` qu'aucune annulation n'a encore retirées (ni laissées) :
    /// (numéro, copie, identité du fichier fini).
    fn remaining_copies(&self, target: u64) -> Vec<(u32, PathBuf, FileIdentity)> {
        let removed: BTreeSet<PathBuf> = self
            .batches
            .values()
            .filter(|state| state.undoes == Some(target))
            .flat_map(|state| state.trashed.values().map(|item| item.original.clone()))
            .collect();
        self.batches.get(&target).map_or_else(Vec::new, |state| {
            state
                .copy_verified
                .iter()
                .filter(|(seq, _)| !self.restored.contains(&(target, **seq)))
                .filter_map(|(seq, identity)| {
                    let (_, copy) = state.copy_intents.get(seq)?;
                    (!removed.contains(copy)).then(|| (*seq, copy.clone(), identity.clone()))
                })
                .collect()
        })
    }

    /// Éléments mis à la corbeille par `target` et pas encore restaurés.
    fn remaining_trashed(&self, target: u64) -> Vec<(u32, TrashedItem)> {
        self.batches.get(&target).map_or_else(Vec::new, |state| {
            state
                .trashed
                .iter()
                .filter(|(seq, _)| !self.restored.contains(&(target, **seq)))
                .map(|(seq, item)| (*seq, item.clone()))
                .collect()
        })
    }

    fn unfinished_batches(&self) -> Vec<u64> {
        self.batches
            .iter()
            .filter(|(_, state)| !state.finished)
            .map(|(batch, _)| *batch)
            .collect()
    }

    /// Déplacements réussis du rangement `target` qui ne sont pas encore revenus :
    /// (origine, emplacement actuel, identité).
    fn remaining_moves(&self, target: u64) -> Vec<(PathBuf, PathBuf, FileIdentity)> {
        let returned: BTreeSet<PathBuf> = self
            .batches
            .values()
            .filter(|state| state.undoes == Some(target))
            .flat_map(BatchState::done_moves)
            .map(|(current, _, _)| current)
            .collect();
        self.batches.get(&target).map_or_else(Vec::new, |state| {
            state
                .done_moves()
                .into_iter()
                .filter(|(_, current, _)| !returned.contains(current))
                .collect()
        })
    }

    /// Dernier rangement terminé dont il reste des fichiers à faire revenir.
    fn last_undoable(&self) -> Option<u64> {
        self.batches
            .iter()
            .rev()
            .find(|(batch, state)| {
                state.direction == Some(Direction::Apply)
                    && state.finished
                    && (!self.remaining_moves(**batch).is_empty()
                        || !self.remaining_trashed(**batch).is_empty()
                        || !self.remaining_copies(**batch).is_empty())
            })
            .map(|(batch, _)| *batch)
    }
}
