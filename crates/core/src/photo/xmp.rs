//! Notes, choix et étiquettes dans des fichiers XMP **à côté** des photos (SPEC-photo §2.5,
//! PLAN §10.4 P11). Les RAW, JPEG et vidéos ne sont jamais ouverts en écriture.
//!
//! - Étoiles : `xmp:Rating` 0 à 5 ; **rejet : `xmp:Rating = -1`** (convention de Bridge,
//!   PLAN P-Q7 ; le « garder » de Lightroom n'a pas d'équivalent portable, il reste dans le coffre).
//! - Étiquette : `xmp:Label` (« Red », « Yellow », « Green », « Blue »).
//! - Un XMP existant est **mis à jour**, pas remplacé : seuls ces deux champs changent, les
//!   réglages de Lightroom (`crs:*`) et le reste sont gardés.

use std::path::{Path, PathBuf};

use super::cull::{Choice, Label, Mark};

/// Fichier XMP d'une photo : même nom, extension `.xmp` (DSC0001.ARW → DSC0001.xmp).
pub fn sidecar(photo: &Path) -> PathBuf {
    photo.with_extension("xmp")
}

/// Ce qu'un XMP dit d'une photo.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct XmpMarks {
    pub rating: Option<i32>,
    pub label: Option<String>,
}

/// Valeur d'un champ `xmp:<name>`, en attribut (`xmp:Rating="3"`) ou en élément
/// (`<xmp:Rating>3</xmp:Rating>`).
fn field(xml: &str, name: &str) -> Option<String> {
    let attribute = format!("xmp:{name}=\"");
    if let Some(start) = xml.find(&attribute) {
        let rest = &xml[start + attribute.len()..];
        return rest.find('"').map(|end| rest[..end].to_owned());
    }
    let open = format!("<xmp:{name}>");
    let close = format!("</xmp:{name}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    Some(xml[start..end].trim().to_owned())
}

/// Lit les étoiles et l'étiquette d'un XMP.
pub fn read(xml: &str) -> XmpMarks {
    XmpMarks {
        rating: field(xml, "Rating").and_then(|r| r.trim().parse().ok()),
        label: field(xml, "Label").filter(|l| !l.is_empty()),
    }
}

const LABELS: [(Label, &str, &[&str]); 4] = [
    (Label::Red, "Red", &["red", "rouge"]),
    (Label::Yellow, "Yellow", &["yellow", "jaune"]),
    (Label::Green, "Green", &["green", "vert"]),
    (Label::Blue, "Blue", &["blue", "bleu"]),
];

/// La marque qu'un XMP décrit (pour reprendre un tri fait ailleurs).
pub fn mark_of(xmp: &XmpMarks) -> Mark {
    let rating = xmp.rating.unwrap_or(0);
    let label = xmp.label.as_deref().and_then(|text| {
        let text = text.to_lowercase();
        LABELS
            .iter()
            .find(|(_, _, names)| names.contains(&text.as_str()))
            .map(|(label, _, _)| *label)
    });
    Mark {
        choice: if rating < 0 {
            Choice::Reject
        } else {
            Choice::Undecided
        },
        stars: u8::try_from(rating.clamp(0, 5)).unwrap_or(0),
        label,
    }
}

fn rating_of(mark: Mark) -> i32 {
    if mark.choice == Choice::Reject {
        -1
    } else {
        i32::from(mark.stars)
    }
}

fn label_name(label: Label) -> &'static str {
    LABELS
        .iter()
        .find(|(known, _, _)| *known == label)
        .map_or("", |(_, name, _)| name)
}

/// Remplace (ou retire, si `value` est `None`) le champ `xmp:<name>`, en attribut ou en
/// élément ; s'il n'existe pas, l'ajoute en attribut à la première `rdf:Description`.
fn set_field(xml: &str, name: &str, value: Option<&str>) -> String {
    let attribute = format!("xmp:{name}=\"");
    if let Some(start) = xml.find(&attribute) {
        let value_start = start + attribute.len();
        if let Some(len) = xml[value_start..].find('"') {
            let end = value_start + len + 1;
            return match value {
                Some(v) => format!("{}{v}\"{}", &xml[..value_start], &xml[end..]),
                // Retire l'attribut et l'espace qui le précède.
                None => format!("{}{}", xml[..start].trim_end(), &xml[end..]),
            };
        }
    }
    let open = format!("<xmp:{name}>");
    let close = format!("</xmp:{name}>");
    if let Some(start) = xml.find(&open)
        && let Some(len) = xml[start..].find(&close)
    {
        let end = start + len + close.len();
        return match value {
            Some(v) => format!("{}{open}{v}{close}{}", &xml[..start], &xml[end..]),
            None => format!("{}{}", &xml[..start], &xml[end..]),
        };
    }
    let Some(value) = value else {
        return xml.to_owned();
    };
    let Some(description) = xml.find("<rdf:Description") else {
        return xml.to_owned();
    };
    let insert = description + "<rdf:Description".len();
    let namespace = if xml.contains("xmlns:xmp=") {
        String::new()
    } else {
        " xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\"".to_owned()
    };
    format!(
        "{}{namespace} xmp:{name}=\"{value}\"{}",
        &xml[..insert],
        &xml[insert..]
    )
}

/// Contenu XMP pour `mark` : l'XMP existant mis à jour (seuls `xmp:Rating` et `xmp:Label`
/// changent), ou un nouveau paquet minimal.
pub fn render(existing: Option<&str>, mark: Mark) -> String {
    let rating = rating_of(mark).to_string();
    let label = mark.label.map(label_name);
    match existing.filter(|x| x.contains("<rdf:Description")) {
        Some(xml) => set_field(&set_field(xml, "Rating", Some(&rating)), "Label", label),
        None => {
            let label = label
                .map(|l| format!("\n    xmp:Label=\"{l}\""))
                .unwrap_or_default();
            format!(
                "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\" x:xmptk=\"Organizer\">\n <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n  <rdf:Description rdf:about=\"\"\n    xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\"\n    xmp:Rating=\"{rating}\"{label}/>\n </rdf:RDF>\n</x:xmpmeta>\n"
            )
        }
    }
}
