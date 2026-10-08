//! Aperçu de rangement : « fichier → destination », calculé sans toucher au disque.

use std::path::{Path, PathBuf};

use crate::forbidden::{ForbiddenReason, ForbiddenRules, Platform};
use crate::identity::FileIdentity;
use crate::learn::{Decision, Learning};
use crate::scan::{ScanReport, SkipReason, Skipped};

/// Schéma de rangement (docs/SPEC.md §3.3). Le classement par date arrive avec l'EXIF.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    ByType,
}

/// Catégorie d'un fichier, d'après son extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    Screenshots,
    Invoices,
    Images,
    Videos,
    Audio,
    Documents,
    Archives,
    Installers,
    Other,
}

impl Category {
    /// Nom du dossier de destination, sous la racine.
    pub fn folder_name(self) -> &'static str {
        match self {
            Category::Screenshots => "Captures d'écran",
            Category::Invoices => "Factures",
            Category::Images => "Images",
            Category::Videos => "Vidéos",
            Category::Audio => "Musique",
            Category::Documents => "Documents",
            Category::Archives => "Archives",
            Category::Installers => "Installeurs",
            Category::Other => "Autres",
        }
    }

    /// Catégorie d'un fichier : règles par nom d'abord (captures d'écran, factures), puis
    /// extension.
    pub fn of(path: &Path) -> Self {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase().replace('’', "'"))
            .unwrap_or_default();
        let extension = path.extension().and_then(|e| e.to_str());
        let by_extension = Category::from_extension(extension);
        let screenshot = [
            "capture d'écran",
            "capture d’écran",
            "screenshot",
            "screen shot",
        ]
        .iter()
        .any(|marker| name.starts_with(marker));
        if screenshot && by_extension == Category::Images {
            Category::Screenshots
        } else if (name.contains("facture") || name.contains("invoice"))
            && extension.is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
        {
            Category::Invoices
        } else {
            by_extension
        }
    }

    /// Explication courte, affichée dans « Pourquoi ? ».
    pub fn reason(self) -> &'static str {
        match self {
            Category::Screenshots => "nom de capture d'écran (règle)",
            Category::Invoices => "PDF dont le nom contient « facture » (règle)",
            Category::Other => "extension inconnue",
            _ => "extension du fichier (règle)",
        }
    }

    /// Catégorie déduite de l'extension (insensible à la casse).
    pub fn from_extension(extension: Option<&str>) -> Self {
        let Some(extension) = extension else {
            return Category::Other;
        };
        match extension.to_ascii_lowercase().as_str() {
            "jpg" | "jpeg" | "png" | "gif" | "heic" | "heif" | "webp" | "tif" | "tiff" | "bmp"
            | "svg" | "arw" | "cr2" | "cr3" | "nef" | "dng" | "raf" | "orf" | "rw2" => {
                Category::Images
            }
            "mp4" | "mov" | "mkv" | "avi" | "webm" | "m4v" => Category::Videos,
            "mp3" | "m4a" | "wav" | "flac" | "aac" | "ogg" | "opus" => Category::Audio,
            "pdf" | "doc" | "docx" | "odt" | "rtf" | "txt" | "md" | "pages" | "xls" | "xlsx"
            | "ods" | "csv" | "numbers" | "ppt" | "pptx" | "odp" | "key" | "epub" => {
                Category::Documents
            }
            "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" => Category::Archives,
            "dmg" | "pkg" | "exe" | "msi" | "deb" | "rpm" | "appimage" => Category::Installers,
            _ => Category::Other,
        }
    }
}

/// Un déplacement proposé. Rien n'est exécuté ici.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedMove {
    pub from: PathBuf,
    pub to: PathBuf,
    pub category: Category,
    /// Identité de la source au moment du scan, revérifiée juste avant d'agir.
    pub identity: FileIdentity,
    /// D'où vient la destination : règle, règle de l'utilisateur ou ressemblance.
    pub stage: Stage,
    /// Explication affichée dans « Pourquoi ? ».
    pub why: String,
}

/// Étage de la cascade qui a décidé (SPEC §3.13 ; pas encore d'étage LLM).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Rule,
    UserRule,
    Similarity,
}

/// Pourquoi un déplacement n'est pas proposé alors que le fichier est candidat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockReason {
    /// La destination tombe dans un dossier interdit.
    ForbiddenDestination(ForbiddenReason),
    /// Le dossier de catégorie existe mais n'est pas un dossier ordinaire utilisable
    /// (lien symbolique, dossier interdit ou illisible, fichier portant ce nom).
    CategoryFolderUnusable(SkipReason),
}

/// Un fichier candidat dont le déplacement est refusé, avec la raison à afficher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockedMove {
    pub from: PathBuf,
    pub to: PathBuf,
    pub reason: BlockReason,
}

/// Aperçu complet, à montrer à l'utilisateur avant toute action.
///
/// Les collisions de noms (deux fichiers vers la même destination, destination déjà
/// occupée) sont résolues par l'exécuteur avec le suffixe « (2) » (incrément 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub root: PathBuf,
    pub moves: Vec<PlannedMove>,
    pub blocked: Vec<BlockedMove>,
    /// Éléments écartés par le scan, avec leur raison.
    pub skipped: Vec<Skipped>,
}

/// Calcule l'aperçu d'un scan selon `scheme`. Fonction pure : aucun accès au disque.
///
/// La destination est revérifiée contre `rules` et contre ce que le scan a vu du dossier
/// de catégorie : un aperçu ne propose jamais d'écrire à travers un lien ou dans un
/// dossier interdit.
pub fn propose(report: &ScanReport, scheme: Scheme, rules: &ForbiddenRules) -> Plan {
    propose_learned(report, scheme, rules, &Learning::default())
}

/// Comme `propose`, en tenant compte des règles de l'utilisateur et de ses rangements passés.
pub fn propose_learned(
    report: &ScanReport,
    scheme: Scheme,
    rules: &ForbiddenRules,
    learning: &Learning,
) -> Plan {
    let Scheme::ByType = scheme;
    let case_insensitive = rules.platform() != Platform::Linux;
    let mut plan = Plan {
        root: report.root.clone(),
        moves: Vec::new(),
        blocked: Vec::new(),
        skipped: report.skipped.clone(),
    };
    for file in &report.files {
        let category = Category::of(&file.path);
        let (folder_name, stage, why) = match learning.decide(&file.path) {
            Some((folder, Decision::UserRule(description))) => {
                (folder, Stage::UserRule, description)
            }
            Some((folder, Decision::Similar { similar, score })) => (
                folder.clone(),
                Stage::Similarity,
                format!(
                    "ressemble à {} fichier(s) que tu as rangé(s) dans {folder}/ : {} (similarité {:.0} %)",
                    similar.len(),
                    similar.join(", "),
                    score * 100.0
                ),
            ),
            None => (
                category.folder_name().to_owned(),
                Stage::Rule,
                category.reason().to_owned(),
            ),
        };
        let folder = report.root.join(&folder_name);
        // Déjà sous son dossier de catégorie, même dans un sous-dossier choisi par
        // l'utilisateur : on n'y touche pas.
        if is_inside(&file.path, &folder, case_insensitive) {
            continue;
        }
        let Some(name) = file.path.file_name() else {
            continue;
        };
        let to = folder.join(name);
        if let Some(reason) = unusable_folder(report, &folder, case_insensitive) {
            plan.blocked.push(BlockedMove {
                from: file.path.clone(),
                to,
                reason: BlockReason::CategoryFolderUnusable(reason),
            });
        } else if let Some(reason) = rules.check(&to.to_string_lossy()) {
            plan.blocked.push(BlockedMove {
                from: file.path.clone(),
                to,
                reason: BlockReason::ForbiddenDestination(reason),
            });
        } else {
            plan.moves.push(PlannedMove {
                from: file.path.clone(),
                to,
                category,
                identity: file.identity.clone(),
                stage,
                why,
            });
        }
    }
    plan
}

/// Le scan a-t-il vu `folder` sous une forme inutilisable comme dossier de destination ?
fn unusable_folder(
    report: &ScanReport,
    folder: &Path,
    case_insensitive: bool,
) -> Option<SkipReason> {
    let same = |path: &Path| {
        is_inside(path, folder, case_insensitive)
            && path.components().count() == folder.components().count()
    };
    if let Some(skipped) = report.skipped.iter().find(|s| same(&s.path)) {
        return Some(skipped.reason.clone());
    }
    report
        .files
        .iter()
        .any(|f| same(&f.path))
        .then_some(SkipReason::NotARegularFile)
}

/// `path` est-il `folder` ou à l'intérieur, composant par composant ?
fn is_inside(path: &Path, folder: &Path, case_insensitive: bool) -> bool {
    if !case_insensitive {
        return path.starts_with(folder);
    }
    let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    lower(path).starts_with(lower(folder))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forbidden::{RulesError, UserDirs};
    use crate::scan::FileEntry;

    #[test]
    fn categories_follow_the_extension_whatever_its_case() {
        assert_eq!(Category::from_extension(Some("PDF")), Category::Documents);
        assert_eq!(Category::from_extension(Some("jpeg")), Category::Images);
        assert_eq!(Category::from_extension(Some("ARW")), Category::Images);
        assert_eq!(Category::from_extension(Some("mov")), Category::Videos);
        assert_eq!(Category::from_extension(Some("flac")), Category::Audio);
        assert_eq!(Category::from_extension(Some("7z")), Category::Archives);
        assert_eq!(Category::from_extension(Some("dmg")), Category::Installers);
        assert_eq!(
            Category::from_extension(Some("AppImage")),
            Category::Installers
        );
        assert_eq!(Category::from_extension(Some("xyz")), Category::Other);
        assert_eq!(Category::from_extension(None), Category::Other);
    }

    #[test]
    fn name_rules_come_before_the_extension() {
        let of = |name: &str| Category::of(Path::new(name));
        assert_eq!(
            of("/r/Capture d’écran 2026-03-01 à 10.12.33.png"),
            Category::Screenshots
        );
        assert_eq!(of("/r/Screenshot 2026-03-01.PNG"), Category::Screenshots);
        assert_eq!(of("/r/facture-octobre.pdf"), Category::Invoices);
        assert_eq!(of("/r/Invoice_123.PDF"), Category::Invoices);
        // Une « facture » qui n'est pas un PDF reste rangée par extension.
        assert_eq!(of("/r/facture.xlsx"), Category::Documents);
        assert_eq!(of("/r/capture.mp4"), Category::Videos);
    }

    fn rules(platform: Platform) -> Result<ForbiddenRules, RulesError> {
        ForbiddenRules::new(
            platform,
            &UserDirs {
                home: "/home/kim".into(),
                app_data: None,
                local_app_data: None,
                system_root: None,
            },
        )
    }

    fn identity() -> FileIdentity {
        FileIdentity {
            size: 1,
            modified: None,
            inode: None,
        }
    }

    fn report(root: &str, files: &[&str]) -> ScanReport {
        ScanReport {
            root: PathBuf::from(root),
            files: files
                .iter()
                .map(|f| FileEntry {
                    path: PathBuf::from(root).join(f),
                    identity: identity(),
                })
                .collect(),
            skipped: Vec::new(),
        }
    }

    #[test]
    fn loose_files_go_to_their_category_folder_under_the_root() -> Result<(), RulesError> {
        let plan = propose(
            &report("/r", &["rapport.pdf", "photo.HEIC"]),
            Scheme::ByType,
            &rules(Platform::Linux)?,
        );
        assert_eq!(
            plan.moves,
            vec![
                PlannedMove {
                    from: "/r/rapport.pdf".into(),
                    to: "/r/Documents/rapport.pdf".into(),
                    category: Category::Documents,
                    identity: identity(),
                    stage: Stage::Rule,
                    why: Category::Documents.reason().to_owned(),
                },
                PlannedMove {
                    from: "/r/photo.HEIC".into(),
                    to: "/r/Images/photo.HEIC".into(),
                    category: Category::Images,
                    identity: identity(),
                    stage: Stage::Rule,
                    why: Category::Images.reason().to_owned(),
                },
            ]
        );
        assert!(plan.blocked.is_empty());
        Ok(())
    }

    #[test]
    fn files_already_inside_their_category_folder_stay_put() -> Result<(), RulesError> {
        let plan = propose(
            &report(
                "/r",
                &["Images/a.png", "Images/vacances/b.jpg", "Images/c.pdf"],
            ),
            Scheme::ByType,
            &rules(Platform::Linux)?,
        );
        // a.png et b.jpg sont déjà rangés (même dans un sous-dossier choisi par l'utilisateur) ;
        // seul c.pdf, mal placé, est proposé.
        assert_eq!(plan.moves.len(), 1);
        assert_eq!(plan.moves[0].to, PathBuf::from("/r/Documents/c.pdf"));
        Ok(())
    }

    #[test]
    fn category_folders_match_without_case_on_macos_and_windows() -> Result<(), RulesError> {
        let files = ["images/a.png"];
        let mac = propose(
            &report("/r", &files),
            Scheme::ByType,
            &rules(Platform::MacOs)?,
        );
        assert!(
            mac.moves.is_empty(),
            "APFS : images/ est le dossier Images/"
        );
        let linux = propose(
            &report("/r", &files),
            Scheme::ByType,
            &rules(Platform::Linux)?,
        );
        assert_eq!(
            linux.moves.len(),
            1,
            "ext4 : images/ et Images/ sont deux dossiers"
        );
        Ok(())
    }

    #[test]
    fn a_category_folder_seen_as_a_link_or_a_file_blocks_the_move() -> Result<(), RulesError> {
        let mut scanned = report("/r", &["a.pdf", "b.png", "Images"]);
        scanned.skipped.push(Skipped {
            path: "/r/Documents".into(),
            reason: SkipReason::SymbolicLink,
        });
        let plan = propose(&scanned, Scheme::ByType, &rules(Platform::Linux)?);
        let reasons: Vec<_> = plan
            .blocked
            .iter()
            .map(|b| (b.from.clone(), b.reason.clone()))
            .collect();
        assert!(reasons.contains(&(
            "/r/a.pdf".into(),
            BlockReason::CategoryFolderUnusable(SkipReason::SymbolicLink)
        )));
        assert!(reasons.contains(&(
            "/r/b.png".into(),
            BlockReason::CategoryFolderUnusable(SkipReason::NotARegularFile)
        )));
        // Le fichier nommé « Images » lui-même, sans extension, part dans Autres/.
        assert_eq!(plan.moves.len(), 1);
        assert_eq!(plan.moves[0].to, PathBuf::from("/r/Autres/Images"));
        Ok(())
    }

    #[test]
    fn a_destination_inside_a_forbidden_area_is_blocked() -> Result<(), RulesError> {
        // Racine fictive sous ~/.config : le scan l'aurait refusée, mais l'aperçu se défend seul.
        let plan = propose(
            &report("/home/kim/.config/x", &["a.pdf"]),
            Scheme::ByType,
            &rules(Platform::Linux)?,
        );
        assert!(plan.moves.is_empty());
        assert_eq!(
            plan.blocked[0].reason,
            BlockReason::ForbiddenDestination(ForbiddenReason::AppConfig)
        );
        Ok(())
    }
}
