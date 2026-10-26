//! Politiques non contournables (docs/SPEC.md §3.17).
//!
//! Toute action — venue de l'interface, d'une règle, de la CLI, du serveur MCP ou de l'IA —
//! est une `Proposal`. Seule `review` peut en faire une `ApprovedAction`, et l'exécuteur
//! n'accepte rien d'autre : contourner les politiques ne compile pas.
//!
//! ```compile_fail,E0451
//! use organizer_core::policy::{Action, ApprovedAction};
//! // Le champ est privé : impossible de fabriquer une approbation hors de ce module.
//! let forged = ApprovedAction { action: Action::Archive { folder: "/x".into() }, summary: None };
//! ```
//!
//! Les politiques de sécurité ne se désactivent pas : `PolicyConfig` ne permet que de les
//! durcir. Chaque refus porte sa raison et, quand il y en a une, une action de repli.

// Les refus portent un chemin et une action de repli : plus gros que ce que clippy aime,
// mais ces fonctions privées ne servent qu'une fois par proposition, hors boucle chaude.
#![allow(clippy::result_large_err)]

use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
use walkdir::WalkDir;

use crate::cloud::{CloudState, CloudSync};
use crate::forbidden::{ForbiddenReason, ForbiddenRules};
use crate::identity::FileIdentity;
use crate::plan::Plan;
use crate::scan;

/// Une action sur le disque, telle qu'on la propose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Move {
        from: PathBuf,
        to: PathBuf,
        identity: FileIdentity,
    },
    Trash {
        path: PathBuf,
        /// Identité vue lors de la revue (fichier : complète ; dossier : inode).
        identity: Option<FileIdentity>,
    },
    Archive {
        folder: PathBuf,
    },
    /// Copier `from` vers `to` (nouveau fichier, jamais par-dessus un autre) ; l'original ne
    /// bouge pas. Sert à constituer un dossier de documents à envoyer. Avec `rendered`, le
    /// nouveau fichier reçoit ce contenu, préparé à partir de `from` (document filigrané) au
    /// lieu d'une copie à l'identique ; `from` est vérifié de la même façon.
    Copy {
        from: PathBuf,
        to: PathBuf,
        identity: FileIdentity,
        rendered: Option<Rendered>,
    },
}

/// Contenu préparé pour une copie (document filigrané…). Affiché par sa taille seulement.
#[derive(Clone, PartialEq, Eq)]
pub struct Rendered(pub std::sync::Arc<[u8]>);

impl Rendered {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes.into())
    }
}

impl fmt::Debug for Rendered {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Rendered({} octets)", self.0.len())
    }
}

impl Action {
    /// Chemin principal concerné.
    pub fn path(&self) -> &Path {
        match self {
            Action::Move { from, .. } => from,
            Action::Trash { path, .. } => path,
            Action::Archive { folder } => folder,
            Action::Copy { from, .. } => from,
        }
    }

    fn is_destructive(&self) -> bool {
        !matches!(self, Action::Move { .. } | Action::Copy { .. })
    }

    /// Chemins que l'action lit ou écrit.
    fn touched_paths(&self) -> Vec<PathBuf> {
        match self {
            Action::Move { from, to, .. } => vec![from.clone(), to.clone()],
            Action::Trash { path, .. } => vec![path.clone()],
            Action::Archive { folder } => vec![folder.clone()],
            Action::Copy { from, to, .. } => vec![from.clone(), to.clone()],
        }
    }
}

/// D'où vient une proposition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    User,
    Rule,
    Ai,
    Cli,
    /// Un client MCP : peut proposer, jamais faire exécuter (SPEC §3.21).
    Mcp,
}

/// Une action proposée, pas encore autorisée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    pub action: Action,
    pub origin: Origin,
}

impl Proposal {
    /// Les déplacements d'un aperçu, comme propositions.
    pub fn from_plan(plan: &Plan, origin: Origin) -> Vec<Proposal> {
        plan.moves
            .iter()
            .map(|planned| Proposal {
                action: Action::Move {
                    from: planned.from.clone(),
                    to: planned.to.clone(),
                    identity: planned.identity.clone(),
                },
                origin,
            })
            .collect()
    }
}

/// Contenu d'un élément tel que la revue l'a vu : l'exécuteur le remesure juste avant
/// d'agir et refuse s'il a changé (une photo glissée dans un dossier à jeter, par exemple).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentSummary {
    pub files: usize,
    pub dirs: usize,
    pub bytes: u64,
    /// Date la plus récente (modification ou création) de l'élément et de son contenu.
    pub newest: Option<SystemTime>,
}

impl ContentSummary {
    /// Mesure `path` (sans suivre les liens).
    pub fn measure(path: &Path) -> std::io::Result<Self> {
        let mut summary = ContentSummary {
            files: 0,
            dirs: 0,
            bytes: 0,
            newest: None,
        };
        for entry in WalkDir::new(path).follow_links(false) {
            let entry = entry.map_err(std::io::Error::other)?;
            let meta = entry.metadata().map_err(std::io::Error::other)?;
            if meta.is_dir() {
                summary.dirs += 1;
            } else {
                summary.files += 1;
                summary.bytes = summary.bytes.saturating_add(meta.len());
            }
            for time in [meta.modified(), meta.created()].into_iter().flatten() {
                summary.newest = Some(summary.newest.map_or(time, |n| n.max(time)));
            }
        }
        Ok(summary)
    }
}

/// Une action autorisée par les politiques. Ne se construit que dans ce module.
#[derive(Debug, PartialEq, Eq)]
pub struct ApprovedAction {
    action: Action,
    summary: Option<ContentSummary>,
}

impl ApprovedAction {
    /// L'action autorisée.
    pub fn action(&self) -> &Action {
        &self.action
    }

    /// Pour une action destructrice : le contenu jugé, à retrouver à l'identique.
    pub fn summary(&self) -> Option<&ContentSummary> {
        self.summary.as_ref()
    }
}

/// Lot autorisé, consommé par l'exécuteur (une approbation ne sert qu'une fois).
///
/// ```compile_fail,E0451
/// use organizer_core::policy::ApprovedBatch;
/// // Champs privés : impossible de fabriquer un lot approuvé hors du module.
/// let forged = ApprovedBatch { root: "/x".into(), actions: Vec::new() };
/// ```
#[derive(Debug, PartialEq, Eq)]
pub struct ApprovedBatch {
    root: PathBuf,
    actions: Vec<ApprovedAction>,
}

impl ApprovedBatch {
    /// Racine du lot.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Actions autorisées, dans l'ordre proposé.
    pub fn actions(&self) -> &[ApprovedAction] {
        &self.actions
    }
}

/// Accord de l'utilisateur sur la liste qu'il a vue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Consent {
    /// Rien n'a été validé : aucune action.
    None,
    /// Aperçu validé (« Appliquer »).
    Validated,
    /// Aperçu validé puis récapitulatif des gros lots confirmé une seconde fois.
    ValidatedTwice,
}

/// Seuils réglables, mais seulement dans le sens le plus prudent, et politiques ajoutées
/// par l'utilisateur (on peut en ajouter, jamais retirer celles de sécurité).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyConfig {
    trash_min_age_days: u32,
    second_confirmation_items: usize,
    second_confirmation_bytes: u64,
    never_trash_under: Vec<PathBuf>,
    never_touch_under: Vec<PathBuf>,
}

impl Default for PolicyConfig {
    fn default() -> Self {
        PolicyConfig {
            trash_min_age_days: 30,
            second_confirmation_items: 50,
            second_confirmation_bytes: 5 * 1024 * 1024 * 1024,
            never_trash_under: Vec::new(),
            never_touch_under: Vec::new(),
        }
    }
}

impl PolicyConfig {
    /// Allonge le délai avant corbeille ; une valeur plus courte que l'actuelle est ignorée.
    pub fn with_trash_min_age_days(mut self, days: u32) -> Self {
        self.trash_min_age_days = self.trash_min_age_days.max(days);
        self
    }

    /// Abaisse le nombre d'éléments au-delà duquel une seconde confirmation est exigée.
    pub fn with_second_confirmation_items(mut self, items: usize) -> Self {
        self.second_confirmation_items = self.second_confirmation_items.min(items);
        self
    }

    /// Abaisse le volume au-delà duquel une seconde confirmation est exigée.
    pub fn with_second_confirmation_bytes(mut self, bytes: u64) -> Self {
        self.second_confirmation_bytes = self.second_confirmation_bytes.min(bytes);
        self
    }

    /// Politique ajoutée : rien sous `path` ne part jamais à la corbeille.
    pub fn never_trash_under(mut self, path: PathBuf) -> Self {
        self.never_trash_under.push(path);
        self
    }

    /// Politique ajoutée : aucune action sur `path` ni en dessous.
    pub fn never_touch_under(mut self, path: PathBuf) -> Self {
        self.never_touch_under.push(path);
        self
    }
}

/// Catégories jamais proposées à la corbeille (SPEC §3.5, §3.17).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtectedCategory {
    PersonalMedia,
    AdminPapers,
    Code,
    Backup,
}

impl fmt::Display for ProtectedCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ProtectedCategory::PersonalMedia => "photos ou vidéos personnelles",
            ProtectedCategory::AdminPapers => "papiers administratifs",
            ProtectedCategory::Code => "code source",
            ProtectedCategory::Backup => "sauvegarde",
        })
    }
}

/// Pourquoi une proposition est refusée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicyReason {
    Forbidden(PathBuf, ForbiddenReason),
    OutsideRoot(PathBuf),
    /// Modifié il y a moins de `min_days` jours.
    RecentlyModified {
        path: PathBuf,
        min_days: u32,
    },
    Protected(PathBuf, ProtectedCategory),
    Cloud(PathBuf, CloudState),
    /// Aucun aperçu validé.
    NotValidated,
    /// Lot trop gros : récapitulatif à confirmer une seconde fois.
    NeedsSecondConfirmation {
        items: usize,
        bytes: u64,
    },
    /// Les clients MCP ne font jamais exécuter.
    FromMcp,
    /// Disparu, illisible ou changé de nature depuis l'aperçu.
    Unavailable(PathBuf, String),
    /// Politique ajoutée par l'utilisateur.
    UserPolicy(PathBuf),
    /// Une autre action du même lot touche ce qui serait jeté ou archivé : refusé, pour
    /// qu'un déplacement ne fasse pas entrer un fichier dans un dossier à jeter.
    OverlapsAnotherAction(PathBuf),
    /// Déplacement vers l'endroit où le fichier est déjà : il serait renommé « (2) ».
    AlreadyThere(PathBuf),
}

impl PolicyReason {
    /// La raison seule, sans le chemin : pour l'afficher à côté de l'élément concerné.
    pub fn short(&self) -> String {
        match self {
            PolicyReason::Forbidden(_, reason) => reason.to_string(),
            PolicyReason::OutsideRoot(_) => "hors du dossier organisé".into(),
            PolicyReason::RecentlyModified { min_days, .. } => {
                format!("modifié il y a moins de {min_days} jours, jamais à la corbeille")
            }
            PolicyReason::Protected(_, category) => format!("{category}, jamais à la corbeille"),
            PolicyReason::Cloud(_, state) => format!(
                "fichier cloud {} : aucune action pour l'instant",
                match state {
                    CloudState::NotDownloaded => "non téléchargé",
                    CloudState::Transferring => "en cours de transfert",
                    CloudState::Local => "local",
                }
            ),
            PolicyReason::NotValidated => "aperçu non validé".into(),
            PolicyReason::NeedsSecondConfirmation { items, bytes } => format!(
                "lot important ({items} éléments, {} Mo) : seconde confirmation requise",
                bytes / (1024 * 1024)
            ),
            PolicyReason::FromMcp => "un client MCP ne peut pas faire exécuter".into(),
            PolicyReason::Unavailable(_, why) => why.clone(),
            PolicyReason::UserPolicy(_) => "protégé par une de tes politiques".into(),
            PolicyReason::OverlapsAnotherAction(_) => {
                "une autre action du même lot touche cet élément".into()
            }
            PolicyReason::AlreadyThere(_) => "déjà à cet endroit".into(),
        }
    }
}

impl fmt::Display for PolicyReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PolicyReason::Unavailable(path, why) => write!(f, "{} : {why}", path.display()),
            PolicyReason::Forbidden(path, _)
            | PolicyReason::OutsideRoot(path)
            | PolicyReason::RecentlyModified { path, .. }
            | PolicyReason::Protected(path, _)
            | PolicyReason::Cloud(path, _)
            | PolicyReason::UserPolicy(path)
            | PolicyReason::OverlapsAnotherAction(path)
            | PolicyReason::AlreadyThere(path) => {
                write!(f, "{} : {}", self.short(), path.display())
            }
            PolicyReason::NotValidated
            | PolicyReason::NeedsSecondConfirmation { .. }
            | PolicyReason::FromMcp => f.write_str(&self.short()),
        }
    }
}

/// Une proposition refusée, avec sa raison et une action de repli éventuelle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub proposal: Proposal,
    pub reason: PolicyReason,
    /// Ce que le moteur peut proposer à la place (ex. archiver au lieu de jeter).
    pub suggestion: Option<Action>,
}

/// Résultat d'une revue.
#[derive(Debug)]
pub struct Review {
    pub approved: ApprovedBatch,
    pub refused: Vec<Refusal>,
}

/// Ce dont les politiques ont besoin pour juger.
pub struct PolicyContext<'a> {
    pub rules: &'a ForbiddenRules,
    pub cloud: &'a dyn CloudSync,
    pub config: PolicyConfig,
}

/// Juge chaque proposition. Seules celles qui passent toutes les politiques sont approuvées.
pub fn review(
    root: &Path,
    proposals: Vec<Proposal>,
    ctx: &PolicyContext<'_>,
    consent: Consent,
) -> Review {
    review_at(root, proposals, ctx, consent, SystemTime::now())
}

/// La même revue, jugée à la date `now`. Sert aux tests : sous Linux, la date de création
/// d'un fichier ne peut pas être reculée, donc un fichier de test n'est jamais « ancien ».
pub fn review_at(
    root: &Path,
    proposals: Vec<Proposal>,
    ctx: &PolicyContext<'_>,
    consent: Consent,
    now: SystemTime,
) -> Review {
    let mut approved: Vec<(Proposal, Option<ContentSummary>)> = Vec::new();
    let mut refused = Vec::new();
    let mut destructive_items = 0usize;
    let mut destructive_bytes = 0u64;
    let touched: Vec<PathBuf> = proposals
        .iter()
        .flat_map(|p| p.action.touched_paths())
        .collect();

    for proposal in proposals {
        let overlap = proposal.action.is_destructive().then(|| {
            let target = proposal.action.path();
            // Le chemin lui-même est touché une fois par sa propre action.
            let hits = touched.iter().filter(|p| p.starts_with(target)).count();
            hits > 1
        });
        if overlap == Some(true) {
            refused.push(Refusal {
                reason: PolicyReason::OverlapsAnotherAction(proposal.action.path().to_path_buf()),
                proposal,
                suggestion: None,
            });
            continue;
        }
        match judge(root, &proposal, ctx, consent, now) {
            Ok((action, summary)) => {
                if let Some(summary) = &summary {
                    destructive_items += 1;
                    destructive_bytes = destructive_bytes.saturating_add(summary.bytes);
                }
                approved.push((
                    Proposal {
                        action,
                        origin: proposal.origin,
                    },
                    summary,
                ));
            }
            Err((reason, suggestion)) => refused.push(Refusal {
                proposal,
                reason,
                suggestion,
            }),
        }
    }

    // Lot trop gros sans seconde confirmation : aucune action destructrice ne passe.
    let too_big = destructive_items > ctx.config.second_confirmation_items
        || destructive_bytes > ctx.config.second_confirmation_bytes;
    if too_big && consent != Consent::ValidatedTwice {
        let (destructive, kept): (Vec<_>, Vec<_>) = approved
            .into_iter()
            .partition(|(_, summary)| summary.is_some());
        approved = kept;
        refused.extend(destructive.into_iter().map(|(proposal, _)| Refusal {
            proposal,
            reason: PolicyReason::NeedsSecondConfirmation {
                items: destructive_items,
                bytes: destructive_bytes,
            },
            suggestion: None,
        }));
    }

    Review {
        approved: ApprovedBatch {
            root: root.to_path_buf(),
            actions: approved
                .into_iter()
                .map(|(proposal, summary)| ApprovedAction {
                    action: proposal.action,
                    summary,
                })
                .collect(),
        },
        refused,
    }
}

type Judgement = Result<(Action, Option<ContentSummary>), (PolicyReason, Option<Action>)>;

/// Deux chemins désignent-ils la même place ? Comparés comme le système de fichiers les
/// compare : forme Unicode, et casse sauf sous Linux.
fn same_place(a: &Path, b: &Path, platform: crate::forbidden::Platform) -> bool {
    let key = |p: &Path| {
        let text: String = p.to_string_lossy().nfc().collect();
        if platform == crate::forbidden::Platform::Linux {
            text
        } else {
            text.to_lowercase()
        }
    };
    a == b || key(a) == key(b)
}

/// Toutes les politiques pour une proposition. Rend l'action à approuver — pour une mise à
/// la corbeille, avec l'identité **observée** — et, si elle est destructrice, le contenu vu.
fn judge(
    root: &Path,
    proposal: &Proposal,
    ctx: &PolicyContext<'_>,
    consent: Consent,
    now: SystemTime,
) -> Judgement {
    let refuse = |reason| Err((reason, None));
    if proposal.origin == Origin::Mcp {
        return refuse(PolicyReason::FromMcp);
    }
    if consent == Consent::None {
        return refuse(PolicyReason::NotValidated);
    }
    for path in proposal.action.touched_paths() {
        if let Some(rule) = ctx
            .config
            .never_touch_under
            .iter()
            .find(|p| path.starts_with(p))
        {
            return refuse(PolicyReason::UserPolicy(rule.clone()));
        }
    }
    match &proposal.action {
        Action::Move { from, to, .. } => {
            // Déjà à destination : l'exécuteur trouverait la place prise par le fichier
            // lui-même et le renommerait « (2) » à chaque fois.
            if same_place(from, to, ctx.rules.platform()) {
                return refuse(PolicyReason::AlreadyThere(from.clone()));
            }
            // On ne déplace que des fichiers ordinaires ; un dossier passe par l'archivage.
            if !fs::symlink_metadata(from).is_ok_and(|meta| meta.is_file()) {
                return refuse(PolicyReason::Unavailable(
                    from.clone(),
                    "pas un fichier".into(),
                ));
            }
            allowed_path(root, from, ctx)?;
            allowed_path(root, to, ctx)?;
            local_file(from, ctx)?;
            Ok((proposal.action.clone(), None))
        }
        Action::Trash { path, identity } => {
            allowed_path(root, path, ctx)?;
            if let Some(rule) = ctx
                .config
                .never_trash_under
                .iter()
                .find(|p| path.starts_with(p))
            {
                return refuse(PolicyReason::UserPolicy(rule.clone()));
            }
            let content = inspect(root, path, ctx)?;
            if let Some((file, category)) = content.protected {
                let suggestion = content.is_dir.then(|| Action::Archive {
                    folder: path.clone(),
                });
                return Err((PolicyReason::Protected(file, category), suggestion));
            }
            let Some(newest) = content.summary.newest else {
                return refuse(PolicyReason::Unavailable(
                    path.clone(),
                    "date illisible".into(),
                ));
            };
            let min = Duration::from_secs(u64::from(ctx.config.trash_min_age_days) * 86_400);
            // Un dossier vide ne contient aucun travail : le délai de 30 jours ne s'applique pas.
            // L'exécuteur remesure son contenu juste avant d'agir (un fichier arrivé entre-temps
            // fait échouer la mise à la corbeille).
            let empty_folder = content.is_dir && is_empty_folder(path);
            // Une date dans le futur compte comme « à l'instant ».
            if !empty_folder && now.duration_since(newest).unwrap_or(Duration::ZERO) < min {
                return refuse(PolicyReason::RecentlyModified {
                    path: path.clone(),
                    min_days: ctx.config.trash_min_age_days,
                });
            }
            // L'identité retenue est celle que la revue a observée : si la proposition en
            // annonçait une autre, l'élément a changé entre-temps.
            if identity
                .as_ref()
                .is_some_and(|expected| expected.inode != content.identity.inode)
            {
                return refuse(PolicyReason::Unavailable(
                    path.clone(),
                    "changé depuis l'aperçu".into(),
                ));
            }
            let observed = Action::Trash {
                path: path.clone(),
                identity: Some(content.identity),
            };
            Ok((observed, Some(content.summary)))
        }
        Action::Archive { folder } => {
            allowed_path(root, folder, ctx)?;
            let content = inspect(root, folder, ctx)?;
            if !content.is_dir {
                return refuse(PolicyReason::Unavailable(
                    folder.clone(),
                    "pas un dossier".into(),
                ));
            }
            Ok((proposal.action.clone(), Some(content.summary)))
        }
        Action::Copy { from, to, .. } => {
            if same_place(from, to, ctx.rules.platform()) {
                return refuse(PolicyReason::AlreadyThere(from.clone()));
            }
            // On ne copie que des fichiers ordinaires.
            if !fs::symlink_metadata(from).is_ok_and(|meta| meta.is_file()) {
                return refuse(PolicyReason::Unavailable(
                    from.clone(),
                    "pas un fichier".into(),
                ));
            }
            allowed_path(root, from, ctx)?;
            allowed_path(root, to, ctx)?;
            local_file(from, ctx)?;
            Ok((proposal.action.clone(), None))
        }
    }
}

/// Sous la racine, sans `..`, et hors des dossiers interdits.
fn allowed_path(
    root: &Path,
    path: &Path,
    ctx: &PolicyContext<'_>,
) -> Result<(), (PolicyReason, Option<Action>)> {
    let inside = path.strip_prefix(root).is_ok_and(|relative| {
        relative.components().count() > 0
            && relative
                .components()
                .all(|c| matches!(c, Component::Normal(_)))
    });
    if !inside {
        return Err((PolicyReason::OutsideRoot(path.to_path_buf()), None));
    }
    if let Some(reason) = ctx.rules.check(&path.to_string_lossy()) {
        return Err((PolicyReason::Forbidden(path.to_path_buf(), reason), None));
    }
    // Chaque dossier entre la racine et l'élément doit être un vrai dossier : un lien
    // symbolique planté dans la racine (`lib → ~/Library/…`) mènerait ailleurs.
    for ancestor in path.ancestors().skip(1).take_while(|a| a.starts_with(root)) {
        match fs::symlink_metadata(ancestor) {
            Ok(meta) if meta.is_dir() => {}
            // Dossier de destination pas encore créé : l'exécuteur le créera et le vérifiera.
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            _ => {
                return Err((
                    PolicyReason::Unavailable(ancestor.to_path_buf(), "pas un vrai dossier".into()),
                    None,
                ));
            }
        }
    }
    // Règles « par contenu » sur chaque dossier entre l'élément et la racine (un plan.json
    // modifié à la main peut viser un fichier au fond d'un dépôt git).
    // L'élément lui-même compte aussi : un dépôt git n'est pas déplaçable en bloc.
    for ancestor in path.ancestors().take_while(|a| a.starts_with(root)) {
        if !fs::symlink_metadata(ancestor).is_ok_and(|meta| meta.is_dir()) {
            continue;
        }
        match scan::content_rule(ancestor, ctx.rules.platform()) {
            Ok(None) => {}
            Ok(Some(reason)) => {
                return Err((
                    PolicyReason::Forbidden(ancestor.to_path_buf(), reason),
                    None,
                ));
            }
            Err(error) => {
                return Err((
                    PolicyReason::Unavailable(ancestor.to_path_buf(), error.to_string()),
                    None,
                ));
            }
        }
    }
    Ok(())
}

fn local_file(path: &Path, ctx: &PolicyContext<'_>) -> Result<(), (PolicyReason, Option<Action>)> {
    match ctx.cloud.state(path) {
        CloudState::Local => Ok(()),
        state => Err((PolicyReason::Cloud(path.to_path_buf(), state), None)),
    }
}

/// Ce qu'on sait d'un élément (et, pour un dossier, de tout son contenu).
struct Content {
    is_dir: bool,
    identity: FileIdentity,
    summary: ContentSummary,
    protected: Option<(PathBuf, ProtectedCategory)>,
}

/// Parcourt l'élément : interdits, cloud, catégories protégées, contenu.
fn inspect(
    root: &Path,
    path: &Path,
    ctx: &PolicyContext<'_>,
) -> Result<Content, (PolicyReason, Option<Action>)> {
    let unavailable =
        |p: &Path, why: String| (PolicyReason::Unavailable(p.to_path_buf(), why), None);
    let meta = fs::symlink_metadata(path).map_err(|e| unavailable(path, e.to_string()))?;
    if meta.file_type().is_symlink() {
        return Err(unavailable(path, "lien symbolique".into()));
    }
    // Un dossier parent au nom protégé (« Impôts/scan001.pdf ») protège son contenu.
    let mut protected = path
        .ancestors()
        .skip(1)
        .take_while(|a| a.starts_with(root) && *a != root)
        .find_map(|a| protected_folder(a).map(|c| (a.to_path_buf(), c)));
    for entry in WalkDir::new(path).follow_links(false) {
        let entry = entry.map_err(|e| unavailable(path, e.to_string()))?;
        let entry_path = entry.path();
        // Dépôt git, node_modules, environnement virtuel, paquet macOS : vus par contenu,
        // avant que le dossier caché `.git` ne masque la vraie raison.
        if entry.file_type().is_dir() {
            match scan::content_rule(entry_path, ctx.rules.platform()) {
                Ok(None) => {}
                Ok(Some(reason)) => {
                    return Err((
                        PolicyReason::Forbidden(entry_path.to_path_buf(), reason),
                        None,
                    ));
                }
                Err(error) => return Err(unavailable(entry_path, error.to_string())),
            }
        }
        if let Some(reason) = ctx.rules.check(&entry_path.to_string_lossy())
            && !(reason == ForbiddenReason::Hidden && entry.file_type().is_file())
        {
            return Err((
                PolicyReason::Forbidden(entry_path.to_path_buf(), reason),
                None,
            ));
        }
        local_file(entry_path, ctx)?;
        if protected.is_none() {
            protected = if entry.file_type().is_dir() {
                protected_folder(entry_path)
            } else {
                protected_category(entry_path)
            }
            .map(|category| (entry_path.to_path_buf(), category));
        }
    }
    let summary = ContentSummary::measure(path).map_err(|e| unavailable(path, e.to_string()))?;
    Ok(Content {
        is_dir: meta.is_dir(),
        identity: FileIdentity::of(&meta),
        summary,
        protected,
    })
}

/// Fichiers que le système dépose tout seul dans un dossier (réglages d'affichage du Finder
/// ou de l'Explorateur) : ils ne rendent pas un dossier « plein ».
pub const SYSTEM_CLUTTER: [&str; 4] = [".DS_Store", ".localized", "Thumbs.db", "desktop.ini"];

/// Vrai si `path` est un dossier qui ne contient, à toutes profondeurs, que des dossiers et
/// des fichiers déposés par le système. Un lien, un fichier illisible : pas vide.
pub fn is_empty_folder(path: &Path) -> bool {
    WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .all(|entry| {
            entry.is_ok_and(|e| {
                e.file_type().is_dir()
                    || (e.file_type().is_file()
                        && SYSTEM_CLUTTER
                            .iter()
                            .any(|name| e.file_name() == std::ffi::OsStr::new(name)))
            })
        })
}

/// Catégorie protégée d'un dossier, d'après son seul nom (« Impôts », « Sauvegardes »…).
pub fn protected_folder(path: &Path) -> Option<ProtectedCategory> {
    let name = path.file_name().map(|n| fold(&n.to_string_lossy()))?;
    name_category(&name)
}

/// Catégorie protégée d'un fichier, d'après ses extensions et son nom.
pub fn protected_category(path: &Path) -> Option<ProtectedCategory> {
    const MEDIA: [&str; 31] = [
        "jpg", "jpeg", "heic", "heif", "png", "gif", "webp", "avif", "bmp", "tif", "tiff", "dng",
        "arw", "cr2", "cr3", "crw", "nef", "raf", "orf", "rw2", "pef", "srw", "mp4", "mov", "m4v",
        "avi", "mkv", "webm", "mts", "m2ts", "3gp",
    ];
    const CODE: [&str; 24] = [
        "rs", "py", "js", "ts", "tsx", "jsx", "java", "kt", "c", "h", "cpp", "hpp", "go", "swift",
        "rb", "php", "cs", "sh", "sql", "vue", "svelte", "ipynb", "m", "scala",
    ];
    const BACKUP: [&str; 4] = ["bak", "backup", "tmbackup", "old"];
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    // Toutes les extensions : « photo.jpg.zip » reste une photo.
    let extensions: Vec<&str> = name.split('.').skip(1).collect();
    let has = |list: &[&str]| extensions.iter().any(|e| list.contains(e));
    if has(&MEDIA) {
        Some(ProtectedCategory::PersonalMedia)
    } else if has(&CODE) {
        Some(ProtectedCategory::Code)
    } else if has(&BACKUP) {
        Some(ProtectedCategory::Backup)
    } else {
        name_category(&fold(&name))
    }
}

/// Catégorie d'après les mots d'un nom déjà normalisé par `fold`.
fn name_category(name: &str) -> Option<ProtectedCategory> {
    const PAPERS: [&str; 26] = [
        "facture",
        "contrat",
        "diplome",
        "fiche de paie",
        "fiche-de-paie",
        "bulletin de salaire",
        "bulletin-de-salaire",
        "impot",
        "imposition",
        "attestation",
        "rib",
        "releve",
        "passeport",
        "identite",
        "permis",
        "bail",
        "quittance",
        "assurance",
        "ordonnance",
        "certificat",
        "payslip",
        "invoice",
        "contract",
        "tax",
        "administratif",
        "papiers",
    ];
    if name.contains("sauvegarde") || name.contains("backup") {
        Some(ProtectedCategory::Backup)
    } else if PAPERS.iter().any(|word| contains_word(name, word)) {
        Some(ProtectedCategory::AdminPapers)
    } else {
        None
    }
}

/// Minuscules, sans accents (y compris en forme décomposée NFD), `_` comme espace.
pub fn fold(text: &str) -> String {
    text.nfd()
        .filter(|c| !is_combining_mark(*c))
        .collect::<String>()
        .to_lowercase()
        .replace('_', " ")
}

/// `word` apparaît comme mot, éventuellement au pluriel (« s », « x », « es ») et suivi de
/// chiffres (« Facture2024 ») — mais pas au milieu d'un autre mot (« rib » ≠ « tribu »).
fn contains_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(start, _)| {
        let before = text[..start].chars().next_back();
        let rest = &text[start + word.len()..];
        let rest = rest
            .strip_prefix("es")
            .or_else(|| rest.strip_prefix('s'))
            .or_else(|| rest.strip_prefix('x'))
            .unwrap_or(rest);
        let after = rest.chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphabetic)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_categories_follow_extension_and_name() {
        let p = |name: &str| protected_category(Path::new(name));
        assert_eq!(
            p("/r/IMG_0001.HEIC"),
            Some(ProtectedCategory::PersonalMedia)
        );
        assert_eq!(p("/r/main.rs"), Some(ProtectedCategory::Code));
        assert_eq!(
            p("/r/Sauvegarde iPhone.zip"),
            Some(ProtectedCategory::Backup)
        );
        assert_eq!(
            p("/r/2026-03 Facture électricité.pdf"),
            Some(ProtectedCategory::AdminPapers)
        );
        assert_eq!(
            p("/r/Diplôme_BUT.pdf"),
            Some(ProtectedCategory::AdminPapers)
        );
        assert_eq!(p("/r/RIB.pdf"), Some(ProtectedCategory::AdminPapers));
        assert_eq!(
            p("/r/tribune.pdf"),
            None,
            "« rib » au milieu d'un mot ne compte pas"
        );
        assert_eq!(p("/r/installeur.dmg"), None);
    }

    #[test]
    fn configuration_can_only_tighten_the_safety_thresholds() {
        let config = PolicyConfig::default()
            .with_trash_min_age_days(7)
            .with_second_confirmation_items(500)
            .with_second_confirmation_bytes(1);
        assert_eq!(
            config.trash_min_age_days, 30,
            "on ne raccourcit pas le délai"
        );
        assert_eq!(
            config.second_confirmation_items, 50,
            "on ne relève pas la limite"
        );
        assert_eq!(config.second_confirmation_bytes, 1, "on peut la durcir");
        let with_rule = PolicyConfig::default().never_trash_under("/r/Thèse".into());
        assert_eq!(with_rule.never_trash_under.len(), 1);
    }
}
