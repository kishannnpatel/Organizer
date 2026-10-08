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
//! Limite assumée : `ApprovedAction` (incrément 4) n'existe pas encore ; d'ici là,
//! l'exécuteur revérifie lui-même les dossiers interdits, la racine et l'identité.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::forbidden::{ForbiddenReason, ForbiddenRules};
use crate::identity::FileIdentity;
use crate::journal::{Direction, Journal, JournalError, Record};
use crate::plan::Plan;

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
}

impl BatchReport {
    fn new(batch: u64) -> Self {
        BatchReport {
            batch,
            moved: Vec::new(),
            failed: Vec::new(),
            kept_dirs: Vec::new(),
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
                f.write_str("un rangement précédent a été interrompu : reprise nécessaire")
            }
            ExecError::NothingToUndo => f.write_str("aucun rangement à annuler"),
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

/// Applique les déplacements de `plan` (ceux que l'utilisateur a validés).
pub fn apply(
    journal: &mut Journal,
    rules: &ForbiddenRules,
    plan: &Plan,
) -> Result<BatchReport, ExecError> {
    ensure_clean(journal)?;
    let mut batch = Batch::start(journal, rules, &plan.root, Direction::Apply, None)?;
    let mut report = BatchReport::new(batch.id);
    for planned in &plan.moves {
        let result = batch.move_file(&planned.from, &planned.to, |current| {
            current == &planned.identity
        });
        record_outcome(&mut report, &planned.from, result)?;
    }
    batch.finish()?;
    Ok(report)
}

/// Annule les déplacements restants du dernier rangement : chaque fichier revient à sa
/// place d'origine (avec « (2) » si elle a été reprise entre-temps), puis les dossiers
/// créés par le rangement sont retirés s'ils sont vides. Une annulation partielle (fichier
/// modifié, crash…) peut être relancée : seuls les fichiers pas encore revenus sont traités.
pub fn undo_last(journal: &mut Journal, rules: &ForbiddenRules) -> Result<BatchReport, ExecError> {
    ensure_clean(journal)?;
    let state = State::read(journal)?;
    let target = state.last_undoable().ok_or(ExecError::NothingToUndo)?;
    let info = &state.batches[&target];
    let remaining = state.remaining_moves(target);

    let mut batch = Batch::start(journal, rules, &info.root, Direction::Undo, Some(target))?;
    let mut report = BatchReport::new(batch.id);
    for (original, current, identity) in remaining.into_iter().rev() {
        // Même fichier physique qu'au rangement (l'utilisateur a pu le modifier depuis).
        let result = batch.move_file(&current, &original, |now| now.same_file_as(&identity));
        record_outcome(&mut report, &current, result)?;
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

/// Termine les déplacements interrompus par un crash, d'après le journal et l'état du disque.
///
/// Ne supprime jamais un fichier. Le seul nom retiré est l'ancien nom d'un fichier qui a
/// déjà son nouveau nom, et seulement quand l'inode prouve qu'il s'agit du même fichier.
pub fn recover(journal: &mut Journal) -> Result<RecoveryReport, ExecError> {
    let state = State::read(journal)?;
    let mut report = RecoveryReport::default();
    let mut still_open: BTreeSet<u64> = BTreeSet::new();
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

fn ensure_clean(journal: &Journal) -> Result<(), ExecError> {
    let state = State::read(journal)?;
    if state.pending_intents().next().is_some() || !state.unfinished_batches().is_empty() {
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
        let at_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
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
    direction: Option<Direction>,
    undoes: Option<u64>,
    finished: bool,
    created_dirs: Vec<PathBuf>,
    intents: BTreeMap<u32, (PathBuf, PathBuf, FileIdentity)>,
    done: Vec<u32>,
    abandoned: Vec<u32>,
}

impl BatchState {
    /// (source, destination, identité) des déplacements réussis, dans l'ordre.
    fn done_moves(&self) -> Vec<(PathBuf, PathBuf, FileIdentity)> {
        self.done
            .iter()
            .filter_map(|seq| self.intents.get(seq).cloned())
            .collect()
    }
}

/// État reconstitué à partir du journal.
struct State {
    batches: BTreeMap<u64, BatchState>,
}

impl State {
    fn read(journal: &Journal) -> Result<Self, JournalError> {
        let mut batches: BTreeMap<u64, BatchState> = BTreeMap::new();
        for record in journal.records()? {
            match record {
                Record::BatchStarted {
                    batch,
                    root,
                    direction,
                    undoes,
                    ..
                } => {
                    let state = batches.entry(batch).or_default();
                    state.root = root;
                    state.direction = Some(direction);
                    state.undoes = undoes;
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
            }
        }
        Ok(State { batches })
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
                    && !self.remaining_moves(**batch).is_empty()
            })
            .map(|(batch, _)| *batch)
    }
}
