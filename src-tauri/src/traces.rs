//! Envoyer sans traces : ce que des fichiers disent de leur auteur sans qu'on le voie (position
//! GPS d'une photo, auteur et société d'un document…), puis des copies qui ne le disent plus,
//! dans un dossier neuf sur le Bureau. Les originaux ne bougent pas ; les copies passent par les
//! politiques et l'exécuteur, et « Annuler » les retire.

use std::path::{Path, PathBuf};

use organizer_core::exec;
use organizer_core::identity::FileIdentity;
use organizer_core::policy::{Action, Consent, Origin, Proposal, Rendered, review};
use organizer_core::traces::{self, Format};
use organizer_os::{NativeCloud, NativeTrash};
use serde::Serialize;

use crate::{ActDto, AppState, Item, day, policy_context, relative, resolve_root};

/// Taille maximale d'un fichier traité.
const MAX_BYTES: u64 = 300 * 1024 * 1024;
const UNSUPPORTED: &str =
    "format non pris en charge : photos JPEG, PNG et HEIC, PDF, Word, Excel et PowerPoint";
/// Trace signalée mais gardée : elle fait partie du contenu visible.
const KEPT: &str = "commentaires de relecture (gardés : ils font partie du texte)";

/// Lecture faite par le système : propriétés d'un PDF, PDF nettoyé, HEIC converti en JPEG.
type Reader<T> = dyn Fn(&Path) -> Result<T, String>;

/// Ce que le système sait faire pour ce module (remplacé dans les tests).
pub(crate) struct System<'a> {
    pub pdf_properties: &'a Reader<Vec<(String, String)>>,
    pub pdf_clean: &'a Reader<Vec<u8>>,
    pub heic_to_jpeg: &'a Reader<Vec<u8>>,
}

const NATIVE: System<'static> = System {
    pdf_properties: &organizer_os::traces::pdf_properties,
    pdf_clean: &organizer_os::traces::pdf_clean,
    heic_to_jpeg: &organizer_os::traces::heic_to_jpeg,
};

#[derive(Debug, Serialize)]
pub struct TraceDto {
    path: String,
    /// Chemin depuis le dossier personnel.
    shown: String,
    /// Ce que le fichier dit sans qu'on le voie.
    found: Vec<String>,
    /// Pourquoi il ne peut pas être nettoyé (format, fichier illisible…).
    error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CleanedDto {
    /// Chemin complet du dossier créé.
    folder: String,
    result: ActDto,
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    let meta = std::fs::metadata(path).map_err(|_| "introuvable".to_owned())?;
    if !meta.is_file() {
        return Err("pas un fichier".into());
    }
    if meta.len() > MAX_BYTES {
        return Err("fichier trop gros (300 Mo au plus)".into());
    }
    std::fs::read(path).map_err(|e| e.to_string())
}

/// Le chemin choisi, avec son dossier sous sa forme réelle (`/var/…` → `/private/var/…`, sans
/// `..`) : les politiques le comparent au dossier personnel. Le fichier lui-même n'est pas
/// résolu : un lien reste un lien, et il est refusé.
fn real(path: &str) -> PathBuf {
    let path = PathBuf::from(path);
    match (path.parent().map(Path::canonicalize), path.file_name()) {
        (Some(Ok(parent)), Some(name)) => parent.join(name),
        _ => path,
    }
}

/// Ce que dit le fichier au-delà de son contenu visible.
fn inspect(path: &Path, system: &System) -> Result<Vec<String>, String> {
    let format = traces::format(path).ok_or(UNSUPPORTED)?;
    let unreadable = || "fichier illisible ou abîmé".to_owned();
    match format {
        Format::Jpeg => traces::jpeg_traces(&read(path)?).ok_or_else(unreadable),
        Format::Png => traces::png_traces(&read(path)?).ok_or_else(unreadable),
        Format::Office => traces::office_traces(&read(path)?).ok_or_else(unreadable),
        Format::Heic => traces::jpeg_traces(&(system.heic_to_jpeg)(path)?).ok_or_else(unreadable),
        Format::Pdf => {
            let bytes = read(path)?;
            let mut found: Vec<String> = (system.pdf_properties)(path)?
                .into_iter()
                .filter_map(|(key, value)| {
                    let label = match key.as_str() {
                        "Author" => "auteur",
                        "Creator" => "créé avec",
                        "Producer" => "produit par",
                        "Title" => "titre",
                        "Subject" => "sujet",
                        "Keywords" => "mots-clés",
                        "CreationDate" => "date de création",
                        "ModDate" => "date de modification",
                        _ => return None,
                    };
                    let value = value
                        .split(" GMT")
                        .next()
                        .unwrap_or(&value)
                        .trim()
                        .to_owned();
                    Some(format!("{label} : {value}"))
                })
                .collect();
            if traces::pdf_has_xmp(&bytes) {
                found.push("métadonnées XMP (auteur, logiciel, historique)".into());
            }
            Ok(found)
        }
    }
}

/// La copie nettoyée et son extension. Relue avant d'être proposée : s'il reste une trace,
/// rien n'est copié.
fn clean(path: &Path, system: &System) -> Result<(Vec<u8>, &'static str), String> {
    let format = traces::format(path).ok_or(UNSUPPORTED)?;
    let failed = || "nettoyage impossible : fichier illisible ou abîmé".to_owned();
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let same = |e: &str| -> &'static str {
        match e {
            "jpeg" => "jpeg",
            "png" => "png",
            "docx" => "docx",
            "xlsx" => "xlsx",
            "pptx" => "pptx",
            "pdf" => "pdf",
            _ => "jpg",
        }
    };
    let (bytes, left) = match format {
        Format::Jpeg => {
            let bytes = traces::jpeg_clean(&read(path)?).ok_or_else(failed)?;
            let left = traces::jpeg_traces(&bytes).ok_or_else(failed)?;
            (bytes, left)
        }
        Format::Heic => {
            let bytes = traces::jpeg_clean(&(system.heic_to_jpeg)(path)?).ok_or_else(failed)?;
            let left = traces::jpeg_traces(&bytes).ok_or_else(failed)?;
            return if left.is_empty() {
                Ok((bytes, "jpg"))
            } else {
                Err(failed())
            };
        }
        Format::Png => {
            let bytes = traces::png_clean(&read(path)?).ok_or_else(failed)?;
            let left = traces::png_traces(&bytes).ok_or_else(failed)?;
            (bytes, left)
        }
        Format::Office => {
            let bytes = traces::office_clean(&read(path)?).ok_or_else(failed)?;
            let left = traces::office_traces(&bytes).ok_or_else(failed)?;
            (bytes, left)
        }
        Format::Pdf => {
            let bytes = (system.pdf_clean)(path)?;
            let left = if traces::pdf_has_xmp(&bytes) {
                vec!["métadonnées XMP".to_owned()]
            } else {
                Vec::new()
            };
            (bytes, left)
        }
    };
    if left.iter().any(|t| t != KEPT) {
        return Err(failed());
    }
    Ok((bytes, same(&extension)))
}

/// Ce que chaque fichier dit de son auteur sans qu'on le voie. Lecture seule.
#[tauri::command(async)]
pub fn traces_inspect(
    state: tauri::State<'_, AppState>,
    paths: Vec<String>,
) -> Result<Vec<TraceDto>, String> {
    inspect_all(&state, &paths, &NATIVE)
}

pub(crate) fn inspect_all(
    state: &AppState,
    paths: &[String],
    system: &System,
) -> Result<Vec<TraceDto>, String> {
    let home = resolve_root(state, "~")?;
    Ok(paths
        .iter()
        .map(|p| {
            let path = real(p);
            let (found, error) = match inspect(&path, system) {
                Ok(found) => (found, None),
                Err(error) => (Vec::new(), Some(error)),
            };
            TraceDto {
                path: p.clone(),
                shown: relative(&home, &path),
                found,
                error,
            }
        })
        .collect())
}

/// Copies nettoyées des fichiers choisis, dans « Sans traces - 2026-10-26 » sur le Bureau.
#[tauri::command(async)]
pub fn traces_clean(
    state: tauri::State<'_, AppState>,
    paths: Vec<String>,
) -> Result<CleanedDto, String> {
    clean_all(&state, &paths, std::time::SystemTime::now(), &NATIVE)
}

pub(crate) fn clean_all(
    state: &AppState,
    paths: &[String],
    now: std::time::SystemTime,
    system: &System,
) -> Result<CleanedDto, String> {
    let home = resolve_root(state, "~")?;
    let folder = crate::kits::desk(&home).join(format!("Sans traces - {}", day(now)));
    let mut proposals = Vec::new();
    let mut failed = Vec::new();
    for p in paths {
        let from = real(p);
        let shown = relative(&home, &from);
        let Ok(meta) = std::fs::symlink_metadata(&from) else {
            failed.push(Item {
                path: shown,
                detail: "introuvable : déplacé, renommé ou supprimé entre-temps".into(),
            });
            continue;
        };
        match clean(&from, system) {
            Ok((bytes, extension)) => {
                let name = from.file_name().map(PathBuf::from).unwrap_or_default();
                proposals.push(Proposal {
                    action: Action::Copy {
                        to: folder.join(name.with_extension(extension)),
                        from,
                        identity: FileIdentity::of(&meta),
                        rendered: Some(Rendered::new(bytes)),
                    },
                    origin: Origin::User,
                });
            }
            Err(error) => failed.push(Item {
                path: shown,
                detail: format!("{error} ; pas copié"),
            }),
        }
    }
    if proposals.is_empty() && failed.is_empty() {
        return Err("Choisis d'abord des fichiers.".into());
    }
    let rules = state.rules()?;
    let cloud = NativeCloud;
    let checked = review(
        &home,
        proposals,
        &policy_context(&rules, &cloud),
        Consent::Validated,
    );
    let refused = checked
        .refused
        .iter()
        .map(|r| Item {
            path: relative(&home, r.proposal.action.path()),
            detail: r.reason.short(),
        })
        .collect();
    let mut done = Vec::new();
    if !checked.approved.actions().is_empty() {
        let mut guard = state
            .journal
            .lock()
            .map_err(|_| "journal indisponible".to_owned())?;
        let journal = guard.as_mut().map_err(|error| error.clone())?;
        let report = exec::execute(journal, &rules, &NativeTrash, checked.approved)
            .map_err(|e| e.to_string())?;
        done.extend(report.copied.iter().map(|c| Item {
            path: relative(&home, &c.from),
            detail: format!("copie sans traces : {}", relative(&home, &c.to)),
        }));
        failed.extend(report.failed.iter().map(|f| Item {
            path: relative(&home, &f.from),
            detail: f.error.to_string(),
        }));
    }
    Ok(CleanedDto {
        folder: folder.to_string_lossy().into_owned(),
        result: ActDto {
            done,
            failed,
            refused,
            needs_second_confirmation: false,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_system() -> System<'static> {
        System {
            pdf_properties: &|_| Ok(vec![("Author".into(), "Kishan Patel".into())]),
            pdf_clean: &|_| Ok(b"%PDF-1.4 propre".to_vec()),
            heic_to_jpeg: &|_| Err("photo illisible".into()),
        }
    }

    #[test]
    fn clean_copies_land_on_the_desktop_and_the_originals_keep_their_traces()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let home = dir.path().canonicalize()?;
        for folder in ["Desktop", "Documents"] {
            std::fs::create_dir_all(home.join(folder))?;
        }
        let state = crate::tests::test_state(&home)?;
        // Un PNG avec un texte caché, un PDF avec un auteur, un format inconnu.
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        for (kind, body) in [
            (&b"IHDR"[..], &[0u8; 13][..]),
            (b"tEXt", b"Author\0Kishan"),
            (b"IEND", b""),
        ] {
            png.extend_from_slice(&u32::try_from(body.len())?.to_be_bytes());
            png.extend_from_slice(kind);
            png.extend_from_slice(body);
            png.extend_from_slice(&[0, 0, 0, 0]);
        }
        let photo = home.join("Documents/capture.png");
        std::fs::write(&photo, &png)?;
        std::fs::write(home.join("Documents/cv.pdf"), "%PDF auteur")?;
        std::fs::write(home.join("Documents/notes.txt"), "texte")?;
        // Chemins tels qu'un sélecteur peut les donner : sous macOS, le dossier temporaire est
        // « /var/… », un lien vers « /private/var/… » (le dossier personnel, lui, est résolu).
        let paths: Vec<String> = ["capture.png", "cv.pdf", "notes.txt"]
            .iter()
            .map(|n| {
                dir.path()
                    .join("Documents/../Documents")
                    .join(n)
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();

        let seen = inspect_all(&state, &paths, &no_system())?;
        assert_eq!(seen[0].found, ["texte caché « Author »"]);
        assert_eq!(seen[1].found, ["auteur : Kishan Patel"]);
        assert!(
            seen[2]
                .error
                .as_deref()
                .is_some_and(|e| e.starts_with("format non pris en charge"))
        );

        let made = clean_all(
            &state,
            &paths,
            std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_792_972_800),
            &no_system(),
        )?;
        let folder = PathBuf::from(&made.folder);
        assert_eq!(folder, home.join("Desktop/Sans traces - 2026-10-26"));
        assert_eq!(made.result.done.len(), 2, "{:?}", made.result);
        assert_eq!(made.result.failed.len(), 1);
        let copy = std::fs::read(folder.join("capture.png"))?;
        assert_eq!(traces::png_traces(&copy), Some(Vec::new()));
        assert_eq!(std::fs::read(folder.join("cv.pdf"))?, b"%PDF-1.4 propre");
        assert_eq!(std::fs::read(&photo)?, png, "l'original garde tout");
        Ok(())
    }
}
