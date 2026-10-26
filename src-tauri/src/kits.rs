//! Constituer un dossier (dossier de location…) : les pièces demandées, retrouvées sur
//! l'ordinateur, puis copiées dans un dossier neuf sur le Bureau. Les originaux ne bougent
//! pas ; les copies passent par les politiques et l'exécuteur, et s'annulent.

use std::path::{Path, PathBuf};

use organizer_core::analysis;
use organizer_core::exec;
use organizer_core::identity::FileIdentity;
use organizer_core::kits::{self, KITS};
use organizer_core::policy::{Action, Consent, Origin, Proposal, Rendered, review};
use organizer_os::{NativeCloud, NativeTrash};
use serde::Serialize;

use crate::{ActDto, AppState, Item, day, policy_context, relative, scope};

/// Une démarche proposée.
#[derive(Debug, Serialize)]
pub struct KitInfo {
    id: &'static str,
    title: &'static str,
}

#[derive(Debug, Serialize)]
pub struct CandidateDto {
    /// Chemin depuis le dossier personnel.
    path: String,
    modified: String,
    size: u64,
}

#[derive(Debug, Serialize)]
pub struct PieceDto {
    id: &'static str,
    label: &'static str,
    hint: &'static str,
    wanted: usize,
    candidates: Vec<CandidateDto>,
}

/// Les pièces d'une démarche et ce qui a été trouvé pour chacune.
#[derive(Debug, Serialize)]
pub struct KitDto {
    /// Dossier personnel : les chemins sont relatifs à lui.
    root: String,
    kits: Vec<KitInfo>,
    id: &'static str,
    title: &'static str,
    source: &'static str,
    pieces: Vec<PieceDto>,
}

/// Les pièces de la démarche `kit`, cherchées dans les dossiers habituels. Lecture seule.
#[tauri::command(async)]
pub fn kit_find(state: tauri::State<'_, AppState>, kit: String) -> Result<KitDto, String> {
    find(&state, &kit)
}

pub(crate) fn find(state: &AppState, kit: &str) -> Result<KitDto, String> {
    let kit = kits::kit(kit).ok_or("Démarche inconnue.")?;
    let (home, roots) = scope(state, None)?;
    let rules = state.rules()?;
    let files: Vec<(PathBuf, u64)> = analysis::local_files(&roots, &rules, &NativeCloud)
        .into_iter()
        .map(|f| (f.path, f.identity.size))
        .collect();
    Ok(KitDto {
        root: home.to_string_lossy().into_owned(),
        kits: KITS
            .iter()
            .map(|k| KitInfo {
                id: k.id,
                title: k.title,
            })
            .collect(),
        id: kit.id,
        title: kit.title,
        source: kit.source,
        pieces: kits::candidates(kit, &files)
            .into_iter()
            .map(|(piece, found)| PieceDto {
                id: piece.id,
                label: piece.label,
                hint: piece.hint,
                wanted: piece.wanted,
                candidates: found
                    .into_iter()
                    .map(|c| CandidateDto {
                        path: relative(&home, &c.path),
                        modified: c.modified.map_or_else(|| "-".into(), day),
                        size: c.size,
                    })
                    .collect(),
            })
            .collect(),
    })
}

/// Le dossier créé et ce qui y a été copié.
#[derive(Debug, Serialize)]
pub struct BuiltDto {
    /// Chemin complet du dossier constitué.
    folder: String,
    result: ActDto,
}

/// Où poser le dossier : le Bureau s'il existe, sinon le dossier personnel.
pub(crate) fn desk(home: &Path) -> PathBuf {
    ["Desktop", "Bureau"]
        .iter()
        .map(|n| home.join(n))
        .find(|p| p.is_dir())
        .unwrap_or_else(|| home.to_path_buf())
}

/// Rendu d'un document filigrané : (document, texte) → PDF.
type Stamp = dyn Fn(&Path, &str) -> Result<Vec<u8>, String>;

/// Documents qui peuvent recevoir un filigrane : PDF et images.
const STAMPABLE: [&str; 8] = ["pdf", "jpg", "jpeg", "png", "heic", "heif", "tif", "tiff"];

/// Copie les documents choisis (`picks` : pièce → chemins depuis le dossier personnel) dans un
/// dossier neuf sur le Bureau, « Dossier de location - 2026-10-26 », une copie par document,
/// nommée d'après sa pièce. Avec `watermark`, chaque PDF ou image est copié en PDF filigrané de
/// ce texte (incrusté dans l'image des pages). Les originaux ne bougent pas ; « Annuler »
/// retire les copies.
#[tauri::command(async)]
pub fn kit_build(
    state: tauri::State<'_, AppState>,
    kit: String,
    picks: Vec<(String, Vec<String>)>,
    watermark: Option<String>,
) -> Result<BuiltDto, String> {
    build(
        &state,
        &kit,
        picks,
        std::time::SystemTime::now(),
        watermark.as_deref(),
        &organizer_os::stamp::watermark,
    )
}

pub(crate) fn build(
    state: &AppState,
    kit: &str,
    picks: Vec<(String, Vec<String>)>,
    now: std::time::SystemTime,
    watermark: Option<&str>,
    stamp: &Stamp,
) -> Result<BuiltDto, String> {
    let watermark = watermark.map(str::trim).filter(|w| !w.is_empty());
    let kit = kits::kit(kit).ok_or("Démarche inconnue.")?;
    let (home, _) = scope(state, None)?;
    let folder = desk(&home).join(format!("{} - {}", kit.title, day(now)));
    let mut proposals = Vec::new();
    let mut vanished = Vec::new();
    let mut position = 0;
    for piece in kit.pieces {
        let Some((_, paths)) = picks.iter().find(|(id, _)| id == piece.id) else {
            continue;
        };
        if paths.is_empty() {
            continue;
        }
        position += 1;
        for (n, rel) in paths.iter().enumerate() {
            let from = home.join(rel);
            let Ok(meta) = std::fs::symlink_metadata(&from) else {
                vanished.push(Item {
                    path: rel.clone(),
                    detail: "introuvable : déplacé, renommé ou supprimé entre-temps".into(),
                });
                continue;
            };
            let mut to = folder.join(kits::copy_name(position, piece, n + 1, paths.len(), &from));
            let extension = from
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let rendered = match watermark {
                Some(text) if STAMPABLE.contains(&extension.as_str()) && meta.is_file() => {
                    match stamp(&from, text) {
                        Ok(pdf) => {
                            to.set_extension("pdf");
                            Some(Rendered::new(pdf))
                        }
                        // Jamais de copie sans filigrane quand on en a demandé un.
                        Err(error) => {
                            vanished.push(Item {
                                path: rel.clone(),
                                detail: format!("filigrane impossible : {error} ; pas copié"),
                            });
                            continue;
                        }
                    }
                }
                _ => None,
            };
            proposals.push(Proposal {
                action: Action::Copy {
                    to,
                    from,
                    identity: FileIdentity::of(&meta),
                    rendered,
                },
                origin: Origin::User,
            });
        }
    }
    if proposals.is_empty() && vanished.is_empty() {
        return Err("Aucun document choisi.".into());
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
    let mut failed = vanished;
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
            detail: format!("copié dans {}", relative(&home, &c.to)),
        }));
        failed.extend(report.failed.iter().map(|f| Item {
            path: relative(&home, &f.from),
            detail: f.error.to_string(),
        }));
    }
    Ok(BuiltDto {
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

    // Constituer un dossier de location : les pièces sont trouvées d'après le nom (le plus
    // récent d'abord), copiées sur le Bureau sous un nom clair ; les originaux ne bougent pas.
    #[test]
    fn a_rental_file_is_found_and_copied_to_the_desktop() -> Result<(), Box<dyn std::error::Error>>
    {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let home = dir.path().canonicalize()?;
        for folder in ["Desktop", "Documents/Banque", "Downloads"] {
            std::fs::create_dir_all(home.join(folder))?;
        }
        std::fs::write(home.join("Documents/Passeport.pdf"), "passeport")?;
        std::fs::write(home.join("Downloads/Fiche de paie septembre.pdf"), "paie 9")?;
        std::fs::write(home.join("Documents/notes.txt"), "rien")?;
        let state = crate::tests::test_state(&home)?;

        let found = find(&state, "location")?;
        let piece = |id: &str| found.pieces.iter().find(|p| p.id == id);
        assert_eq!(
            piece("identite").map(|p| p.candidates.len()),
            Some(1),
            "la pièce d'identité est trouvée"
        );
        assert_eq!(piece("salaires").map(|p| p.candidates.len()), Some(1));
        assert_eq!(piece("impots").map(|p| p.candidates.len()), Some(0));

        let built = build(
            &state,
            "location",
            vec![
                ("identite".into(), vec!["Documents/Passeport.pdf".into()]),
                (
                    "salaires".into(),
                    vec!["Downloads/Fiche de paie septembre.pdf".into()],
                ),
                ("impots".into(), vec![]),
            ],
            std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_792_972_800),
            None,
            &|_, _| Err("pas de filigrane demandé".into()),
        )?;
        let folder = PathBuf::from(&built.folder);
        assert_eq!(
            folder,
            home.join("Desktop/Dossier de location - 2026-10-26")
        );
        assert_eq!(built.result.done.len(), 2, "{:?}", built.result);
        assert_eq!(
            std::fs::read_to_string(folder.join("01 - Pièce d'identité.pdf"))?,
            "passeport"
        );
        assert_eq!(
            std::fs::read_to_string(folder.join("02 - Bulletins de salaire.pdf"))?,
            "paie 9"
        );
        assert!(home.join("Documents/Passeport.pdf").exists());

        // Les copies ne sont pas reproposées comme pièces la fois suivante.
        let again = find(&state, "location")?;
        assert_eq!(
            again
                .pieces
                .iter()
                .find(|p| p.id == "identite")
                .map(|p| p.candidates.len()),
            Some(1)
        );
        Ok(())
    }

    // Filigrane demandé : chaque PDF ou image est copié en PDF filigrané (le texte est passé
    // tel quel) ; un document qui ne se filigrane pas n'est pas copié du tout ; un document
    // texte est copié tel quel.
    #[test]
    fn a_watermarked_rental_file_never_holds_a_plain_copy() -> Result<(), Box<dyn std::error::Error>>
    {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let home = dir.path().canonicalize()?;
        for folder in ["Desktop", "Documents"] {
            std::fs::create_dir_all(home.join(folder))?;
        }
        std::fs::write(home.join("Documents/CNI.jpg"), "photo")?;
        std::fs::write(home.join("Documents/Fiche de paie.pdf"), "abîmé")?;
        std::fs::write(home.join("Documents/Attestation employeur.docx"), "docx")?;
        let state = crate::tests::test_state(&home)?;
        let stamp = |path: &Path, text: &str| {
            if path.ends_with("CNI.jpg") {
                Ok(format!("%PDF filigrane « {text} »").into_bytes())
            } else {
                Err("document illisible ou format non pris en charge".to_owned())
            }
        };

        let built = build(
            &state,
            "location",
            vec![
                ("identite".into(), vec!["Documents/CNI.jpg".into()]),
                (
                    "salaires".into(),
                    vec!["Documents/Fiche de paie.pdf".into()],
                ),
                (
                    "activite".into(),
                    vec!["Documents/Attestation employeur.docx".into()],
                ),
            ],
            std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_792_972_800),
            Some("Pour l'agence Martin - 26/10/2026"),
            &stamp,
        )?;
        let folder = PathBuf::from(&built.folder);
        assert_eq!(
            std::fs::read_to_string(folder.join("01 - Pièce d'identité.pdf"))?,
            "%PDF filigrane « Pour l'agence Martin - 26/10/2026 »"
        );
        assert!(!folder.join("01 - Pièce d'identité.jpg").exists());
        let names: Vec<String> = std::fs::read_dir(&folder)?
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            !names.iter().any(|n| n.contains("salaire")),
            "pas de copie sans filigrane : {names:?}"
        );
        assert!(names.iter().any(|n| n.ends_with(".docx")), "{names:?}");
        assert!(
            built
                .result
                .failed
                .iter()
                .any(|f| f.detail.starts_with("filigrane impossible"))
        );
        assert_eq!(built.result.done.len(), 2, "{:?}", built.result);
        assert_eq!(
            std::fs::read_to_string(home.join("Documents/CNI.jpg"))?,
            "photo"
        );
        Ok(())
    }
}
