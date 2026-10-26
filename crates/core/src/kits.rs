//! « Constituer un dossier » : les pièces qu'on demande pour une démarche (dossier de
//! location…), retrouvées sur l'ordinateur d'après le nom des fichiers et, pour un RIB, leur
//! contenu (IBAN dont la clé de contrôle est juste). Lecture seule : la copie des pièces
//! choisies passe par les politiques et l'exécuteur (`Action::Copy`), comme le reste.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::analysis::{Sensitive, detect};
use crate::policy::fold;

/// Une pièce d'un dossier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    pub id: &'static str,
    pub label: &'static str,
    /// Ce qui convient, en clair.
    pub hint: &'static str,
    /// Mots ou expressions du nom de fichier (repliés : sans accents ni majuscules).
    pub words: &'static [&'static str],
    /// Nombre de documents attendus (« les 3 derniers bulletins »).
    pub wanted: usize,
    /// Un IBAN valide dans le contenu suffit (RIB).
    pub iban: bool,
}

/// Une démarche et ses pièces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kit {
    pub id: &'static str,
    pub title: &'static str,
    /// D'où vient la liste des pièces.
    pub source: &'static str,
    pub pieces: &'static [Piece],
}

const IDENTITE: &[&str] = &[
    "carte d'identite",
    "carte identite",
    "cni",
    "passeport",
    "passport",
    "permis de conduire",
    "titre de sejour",
];
const ACTIVITE: &[&str] = &[
    "contrat de travail",
    "attestation employeur",
    "attestation d'employeur",
    "certificat de scolarite",
    "carte etudiant",
    "carte d'etudiant",
];
const SALAIRES: &[&str] = &[
    "bulletin de salaire",
    "bulletins de salaire",
    "bulletin de paie",
    "fiche de paie",
    "fiches de paie",
    "payslip",
];
const IMPOTS: &[&str] = &[
    "avis d'imposition",
    "avis imposition",
    "avis d'impot",
    "avis impot",
];

/// Les démarches proposées.
pub const KITS: &[Kit] = &[
    Kit {
        id: "location",
        title: "Dossier de location",
        source: "Pièces qu'un bailleur peut demander (décret n° 2015-1437 du 5 novembre 2015).",
        pieces: &[
            Piece {
                id: "identite",
                label: "Pièce d'identité",
                hint: "carte d'identité, passeport, permis de conduire ou titre de séjour",
                words: IDENTITE,
                wanted: 1,
                iban: false,
            },
            Piece {
                id: "domicile",
                label: "Justificatif de domicile",
                hint: "3 dernières quittances de loyer, attestation d'hébergement ou dernier avis de taxe foncière",
                words: &[
                    "quittance",
                    "attestation d'hebergement",
                    "attestation hebergement",
                    "taxe fonciere",
                    "justificatif de domicile",
                ],
                wanted: 3,
                iban: false,
            },
            Piece {
                id: "activite",
                label: "Situation professionnelle",
                hint: "contrat de travail, attestation de l'employeur, certificat de scolarité ou carte d'étudiant",
                words: ACTIVITE,
                wanted: 1,
                iban: false,
            },
            Piece {
                id: "salaires",
                label: "Bulletins de salaire",
                hint: "les 3 derniers",
                words: SALAIRES,
                wanted: 3,
                iban: false,
            },
            Piece {
                id: "impots",
                label: "Avis d'imposition",
                hint: "le dernier",
                words: IMPOTS,
                wanted: 1,
                iban: false,
            },
        ],
    },
    Kit {
        id: "sur-mesure",
        title: "Dossier sur mesure",
        source: "Les pièces les plus souvent demandées ; décoche celles qu'on ne te demande pas.",
        pieces: &[
            Piece {
                id: "identite",
                label: "Pièce d'identité",
                hint: "carte d'identité, passeport, permis de conduire ou titre de séjour",
                words: IDENTITE,
                wanted: 1,
                iban: false,
            },
            Piece {
                id: "domicile",
                label: "Justificatif de domicile",
                hint: "quittance de loyer ou facture récente d'électricité, de gaz, d'eau ou d'internet",
                words: &[
                    "quittance",
                    "attestation d'hebergement",
                    "attestation hebergement",
                    "justificatif de domicile",
                    "facture edf",
                    "facture engie",
                    "facture electricite",
                    "facture gaz",
                    "facture eau",
                    "facture internet",
                ],
                wanted: 1,
                iban: false,
            },
            Piece {
                id: "rib",
                label: "RIB",
                hint: "relevé d'identité bancaire",
                words: &[
                    "rib",
                    "releve d'identite bancaire",
                    "releve identite bancaire",
                ],
                wanted: 1,
                iban: true,
            },
            Piece {
                id: "impots",
                label: "Avis d'imposition",
                hint: "le dernier",
                words: IMPOTS,
                wanted: 1,
                iban: false,
            },
            Piece {
                id: "salaires",
                label: "Bulletins de salaire",
                hint: "les 3 derniers",
                words: SALAIRES,
                wanted: 3,
                iban: false,
            },
            Piece {
                id: "activite",
                label: "Situation professionnelle",
                hint: "contrat de travail, attestation de l'employeur, certificat de scolarité ou carte d'étudiant",
                words: ACTIVITE,
                wanted: 1,
                iban: false,
            },
            Piece {
                id: "sante",
                label: "Sécurité sociale",
                hint: "attestation de droits ou carte Vitale",
                words: &[
                    "attestation de droits",
                    "attestation droits",
                    "carte vitale",
                    "attestation securite sociale",
                    "ameli",
                ],
                wanted: 1,
                iban: false,
            },
        ],
    },
];

/// La démarche `id`, si elle existe.
pub fn kit(id: &str) -> Option<&'static Kit> {
    KITS.iter().find(|k| k.id == id)
}

/// `pattern` est-il dans `name` (replié) ? Une expression de plusieurs mots est cherchée
/// telle quelle ; un mot seul doit être un mot entier, suivi au plus de chiffres ou d'un
/// « s » (« rib2026 », « quittances »), pour que « rib » ne trouve pas « tribune ».
fn name_has(name: &str, pattern: &str) -> bool {
    if pattern.contains([' ', '\'']) {
        return name.contains(pattern);
    }
    name.split(|c: char| !c.is_alphanumeric()).any(|word| {
        word.strip_prefix(pattern).is_some_and(|rest| {
            rest.is_empty() || rest.chars().all(|c| c.is_ascii_digit() || c == 's')
        })
    })
}

/// Le fichier est-il une copie rangée dans un dossier constitué par l'application ? Ces
/// copies sont voulues : ni doublons à jeter, ni documents sensibles qui traînent.
pub fn inside_a_built_kit(path: &Path) -> bool {
    path.ancestors().skip(1).any(|dir| {
        dir.file_name().is_some_and(|name| {
            let name = name.to_string_lossy();
            KITS.iter().any(|k| name.starts_with(k.title))
        })
    })
}

/// Un document candidat pour une pièce.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub path: PathBuf,
    pub modified: Option<SystemTime>,
    pub size: u64,
}

/// Pour chaque pièce de `kit`, les documents qui conviennent parmi `files` (chemin, taille),
/// du plus récent au plus ancien. Un document déjà copié dans un dossier constitué n'est pas
/// reproposé.
pub fn candidates(kit: &Kit, files: &[(PathBuf, u64)]) -> Vec<(Piece, Vec<Candidate>)> {
    kit.pieces
        .iter()
        .map(|piece| {
            let mut found: Vec<Candidate> = files
                .iter()
                .filter(|(path, _)| !inside_a_built_kit(path))
                .filter(|(path, size)| {
                    let name = path
                        .file_stem()
                        .map(|n| fold(&n.to_string_lossy()))
                        .unwrap_or_default();
                    piece.words.iter().any(|w| name_has(&name, w))
                        || (piece.iban
                            && crate::assistant::readable_text(path, *size)
                                .is_some_and(|text| detect(&text) == Some(Sensitive::Iban)))
                })
                .map(|(path, size)| Candidate {
                    path: path.clone(),
                    modified: std::fs::metadata(path).and_then(|m| m.modified()).ok(),
                    size: *size,
                })
                .collect();
            found.sort_by(|a, b| {
                b.modified
                    .cmp(&a.modified)
                    .then_with(|| a.path.cmp(&b.path))
            });
            (*piece, found)
        })
        .collect()
}

/// Nom de la copie d'une pièce dans le dossier constitué : numéro de la pièce, son nom, et un
/// numéro quand elle compte plusieurs documents (« 04 - Bulletins de salaire 2.pdf »).
pub fn copy_name(position: usize, piece: &Piece, nth: usize, of: usize, original: &Path) -> String {
    let extension = original
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy().to_lowercase()))
        .unwrap_or_default();
    let number = if of > 1 {
        format!(" {nth}")
    } else {
        String::new()
    };
    format!("{position:02} - {}{number}{extension}", piece.label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_match_whole_words_and_phrases() {
        assert!(name_has("rib banque populaire", "rib"));
        assert!(name_has("rib2026", "rib"));
        assert!(!name_has("tribune", "rib"));
        assert!(name_has("avis d'imposition 2025", "avis d'imposition"));
        assert!(name_has("quittances juillet", "quittance"));
    }

    #[test]
    fn copies_are_numbered_by_piece_and_by_document() {
        let kit = kit("location").map(|k| k.pieces[3]);
        assert_eq!(
            kit.map(|piece| copy_name(4, &piece, 2, 3, Path::new("/d/Fiche de paie aout.PDF"))),
            Some("04 - Bulletins de salaire 2.pdf".into())
        );
        let id = KITS[0].pieces[0];
        assert_eq!(
            copy_name(1, &id, 1, 1, Path::new("/d/passeport scan.jpg")),
            "01 - Pièce d'identité.jpg"
        );
    }

    #[test]
    fn every_kit_has_distinct_piece_ids() {
        for kit in KITS {
            let mut ids: Vec<&str> = kit.pieces.iter().map(|p| p.id).collect();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(ids.len(), kit.pieces.len(), "{}", kit.id);
        }
    }
}
