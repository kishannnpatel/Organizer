//! Envoyer sans traces : ce qu'un fichier dit de son auteur sans qu'on le voie (position GPS et
//! appareil d'une photo, auteur et société d'un document Office…), et une copie qui ne le dit
//! plus. Le contenu visible ne change pas. Ici, les formats lus sans aide du système : JPEG,
//! PNG, Word, Excel et PowerPoint ; les PDF et les photos HEIC passent par `organizer-os`.

use std::io::{Cursor, Read, Write};
use std::path::Path;

/// Sorte de fichier, pour le nettoyage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Jpeg,
    Png,
    /// Word, Excel, PowerPoint (`.docx`, `.xlsx`, `.pptx`).
    Office,
    Pdf,
    /// HEIC, HEIF : converti en JPEG par le système.
    Heic,
}

/// Le format d'après l'extension ; `None` si Organizer ne sait pas le nettoyer.
pub fn format(path: &Path) -> Option<Format> {
    let extension = path.extension()?.to_string_lossy().to_lowercase();
    Some(match extension.as_str() {
        "jpg" | "jpeg" => Format::Jpeg,
        "png" => Format::Png,
        "docx" | "xlsx" | "pptx" => Format::Office,
        "pdf" => Format::Pdf,
        "heic" | "heif" => Format::Heic,
        _ => return None,
    })
}

// ---------------------------------------------------------------------------------------
// EXIF (dans un JPEG) : lecture de ce qui compte
// ---------------------------------------------------------------------------------------

/// Lecteur d'un bloc TIFF (EXIF), petit ou grand boutiste.
struct Tiff<'a> {
    data: &'a [u8],
    little: bool,
}

impl<'a> Tiff<'a> {
    fn new(data: &'a [u8]) -> Option<Self> {
        let little = match data.get(..4)? {
            b"II*\0" => true,
            b"MM\0*" => false,
            _ => return None,
        };
        Some(Self { data, little })
    }

    fn u16(&self, at: usize) -> Option<u16> {
        let b: [u8; 2] = self.data.get(at..at + 2)?.try_into().ok()?;
        Some(if self.little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        })
    }

    fn u32(&self, at: usize) -> Option<u32> {
        let b: [u8; 4] = self.data.get(at..at + 4)?.try_into().ok()?;
        Some(if self.little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        })
    }

    /// Entrées d'un répertoire : (étiquette, type, nombre, position de la valeur).
    fn entries(&self, ifd: usize) -> Vec<(u16, u16, u32, usize)> {
        let Some(count) = self.u16(ifd) else {
            return Vec::new();
        };
        (0..usize::from(count).min(512))
            .filter_map(|i| {
                let at = ifd + 2 + i * 12;
                let (tag, kind, n) = (self.u16(at)?, self.u16(at + 2)?, self.u32(at + 4)?);
                let size = match kind {
                    1 | 2 | 6 | 7 => 1,
                    3 | 8 => 2,
                    4 | 9 | 11 => 4,
                    5 | 10 | 12 => 8,
                    _ => return None,
                } * usize::try_from(n).ok()?;
                let value = if size <= 4 {
                    at + 8
                } else {
                    usize::try_from(self.u32(at + 8)?).ok()?
                };
                Some((tag, kind, n, value))
            })
            .collect()
    }

    fn find(&self, ifd: usize, tag: u16) -> Option<(u16, u32, usize)> {
        self.entries(ifd)
            .into_iter()
            .find(|e| e.0 == tag)
            .map(|(_, kind, n, at)| (kind, n, at))
    }

    fn text(&self, ifd: usize, tag: u16) -> Option<String> {
        let (kind, n, at) = self.find(ifd, tag)?;
        if kind != 2 {
            return None;
        }
        let bytes = self.data.get(at..at + usize::try_from(n).ok()?)?;
        let text = String::from_utf8_lossy(bytes)
            .trim_matches(char::from(0))
            .trim()
            .to_owned();
        (!text.is_empty()).then_some(text)
    }

    fn pointer(&self, ifd: usize, tag: u16) -> Option<usize> {
        let (_, _, at) = self.find(ifd, tag)?;
        usize::try_from(self.u32(at)?).ok()
    }

    fn short(&self, ifd: usize, tag: u16) -> Option<u16> {
        let (kind, _, at) = self.find(ifd, tag)?;
        (kind == 3).then(|| self.u16(at)).flatten()
    }

    /// Degrés décimaux d'une coordonnée GPS (trois fractions : degrés, minutes, secondes).
    fn degrees(&self, ifd: usize, tag: u16) -> Option<f64> {
        let (kind, n, at) = self.find(ifd, tag)?;
        if kind != 5 || n < 3 {
            return None;
        }
        let part = |i: usize| {
            let (a, b) = (self.u32(at + i * 8)?, self.u32(at + i * 8 + 4)?);
            (b != 0).then(|| f64::from(a) / f64::from(b))
        };
        Some(part(0)? + part(1)? / 60.0 + part(2)? / 3600.0)
    }
}

/// Ce que dit un bloc EXIF (sans l'en-tête « Exif\0\0 »), et son orientation.
fn exif_traces(tiff: &[u8]) -> (Vec<String>, Option<u16>) {
    let mut found = Vec::new();
    let Some(t) = Tiff::new(tiff) else {
        return (found, None);
    };
    let Some(ifd0) = t.u32(4).and_then(|o| usize::try_from(o).ok()) else {
        return (found, None);
    };
    if let Some(gps) = t.pointer(ifd0, 0x8825) {
        let sign = |reference: Option<String>, negative: &str| {
            if reference.is_some_and(|r| r.eq_ignore_ascii_case(negative)) {
                -1.0
            } else {
                1.0
            }
        };
        match (t.degrees(gps, 2), t.degrees(gps, 4)) {
            (Some(lat), Some(lon)) => found.push(format!(
                "position GPS où la photo a été prise ({:.5}, {:.5})",
                lat * sign(t.text(gps, 1), "S"),
                lon * sign(t.text(gps, 3), "W")
            )),
            _ => found.push("données GPS".into()),
        }
    }
    let device = [t.text(ifd0, 0x010F), t.text(ifd0, 0x0110)]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    if !device.is_empty() {
        found.push(format!("appareil : {device}"));
    }
    let exif = t.pointer(ifd0, 0x8769);
    if let Some(when) = exif
        .and_then(|e| t.text(e, 0x9003))
        .or_else(|| t.text(ifd0, 0x0132))
    {
        found.push(format!("date de prise de vue : {when}"));
    }
    for (tag, label) in [
        (0x013B, "auteur"),
        (0x8298, "copyright"),
        (0x0131, "logiciel"),
    ] {
        if let Some(value) = t.text(ifd0, tag) {
            found.push(format!("{label} : {value}"));
        }
    }
    if let Some(exif) = exif {
        if let Some(owner) = t.text(exif, 0xA430) {
            found.push(format!("propriétaire de l'appareil : {owner}"));
        }
        if t.text(exif, 0xA431).is_some() {
            found.push("numéro de série de l'appareil".into());
        }
    }
    (found, t.short(ifd0, 0x0112))
}

/// Bloc EXIF minimal qui ne garde que l'orientation (sans elle, une photo prise en portrait
/// s'afficherait couchée).
fn orientation_only(orientation: u16) -> Vec<u8> {
    let mut tiff = b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01".to_vec();
    tiff.extend_from_slice(&orientation.to_be_bytes());
    tiff.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    tiff
}

// ---------------------------------------------------------------------------------------
// JPEG
// ---------------------------------------------------------------------------------------

/// Un segment d'en-tête JPEG : marqueur et contenu.
type Segment<'a> = (u8, &'a [u8]);

/// Segments d'en-tête d'un JPEG et position du début de l'image (SOS).
fn jpeg_segments(data: &[u8]) -> Option<(Vec<Segment<'_>>, usize)> {
    if data.get(..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut segments = Vec::new();
    let mut at = 2;
    loop {
        // Octets de remplissage 0xFF avant un marqueur.
        while data.get(at) == Some(&0xFF) && data.get(at + 1) == Some(&0xFF) {
            at += 1;
        }
        if data.get(at)? != &0xFF {
            return None;
        }
        let marker = *data.get(at + 1)?;
        if marker == 0xDA {
            return Some((segments, at));
        }
        let length = usize::from(u16::from_be_bytes([*data.get(at + 2)?, *data.get(at + 3)?]));
        if length < 2 {
            return None;
        }
        segments.push((marker, data.get(at + 4..at + 2 + length)?));
        at += 2 + length;
    }
}

/// Fin de l'image principale (après le marqueur EOI) : ce qui suit (images secondaires,
/// données ajoutées) n'en fait pas partie.
fn jpeg_end(data: &[u8], scan: usize) -> usize {
    let mut at = scan + 2;
    while at + 1 < data.len() {
        if data[at] == 0xFF && data[at + 1] == 0xD9 {
            return at + 2;
        }
        at += 1;
    }
    data.len()
}

fn is_icc(payload: &[u8]) -> bool {
    payload.starts_with(b"ICC_PROFILE\0")
}

/// Ce que dit un JPEG au-delà de l'image. Vide si rien, `None` si ce n'est pas un JPEG.
pub fn jpeg_traces(data: &[u8]) -> Option<Vec<String>> {
    let (segments, scan) = jpeg_segments(data)?;
    let mut found = Vec::new();
    for (marker, payload) in &segments {
        match marker {
            0xE1 if payload.starts_with(b"Exif\0\0") => {
                found.extend(exif_traces(&payload[6..]).0);
            }
            0xE1 => found.push("métadonnées XMP (logiciel, historique, parfois auteur)".into()),
            0xED => found.push("légendes et mots-clés (IPTC)".into()),
            0xFE => found.push("commentaire caché".into()),
            0xE2 if !is_icc(payload) => found.push("images secondaires (profondeur, HDR…)".into()),
            0xE3..=0xEC | 0xEF => found.push("données d'appareil ou de logiciel".into()),
            _ => {}
        }
    }
    if jpeg_end(data, scan) < data.len() {
        found.push("données ajoutées après l'image".into());
    }
    found.dedup();
    Some(found)
}

/// Le JPEG sans métadonnées : gardés seulement ce qui sert à afficher l'image (JFIF, profil de
/// couleurs, Adobe, tables), l'orientation, et l'image elle-même. Les pixels ne sont pas
/// recompressés.
pub fn jpeg_clean(data: &[u8]) -> Option<Vec<u8>> {
    let (segments, scan) = jpeg_segments(data)?;
    let orientation = segments.iter().find_map(|(marker, payload)| {
        (*marker == 0xE1 && payload.starts_with(b"Exif\0\0"))
            .then(|| exif_traces(&payload[6..]).1)
            .flatten()
    });
    let mut out = vec![0xFF, 0xD8];
    let put = |out: &mut Vec<u8>, marker: u8, payload: &[u8]| -> Option<()> {
        out.extend_from_slice(&[0xFF, marker]);
        out.extend_from_slice(&u16::try_from(payload.len() + 2).ok()?.to_be_bytes());
        out.extend_from_slice(payload);
        Some(())
    };
    let mut placed = false;
    for (marker, payload) in &segments {
        let keep = match marker {
            0xE0 | 0xEE => true,
            0xE2 => is_icc(payload),
            0xE1 | 0xE3..=0xED | 0xEF | 0xFE => false,
            _ => true,
        };
        // L'orientation, juste après JFIF (ou en tête).
        if !placed && *marker != 0xE0 {
            if let Some(o) = orientation.filter(|o| (2..=8).contains(o)) {
                put(&mut out, 0xE1, &orientation_only(o))?;
            }
            placed = true;
        }
        if keep {
            put(&mut out, *marker, payload)?;
        }
    }
    out.extend_from_slice(&data[scan..jpeg_end(data, scan)]);
    Some(out)
}

// ---------------------------------------------------------------------------------------
// PNG
// ---------------------------------------------------------------------------------------

/// Un morceau de PNG : type, données, morceau complet (longueur et contrôle compris).
type Chunk<'a> = ([u8; 4], &'a [u8], &'a [u8]);

/// Morceaux d'un PNG.
fn png_chunks(data: &[u8]) -> Option<Vec<Chunk<'_>>> {
    if data.get(..8)? != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let mut chunks = Vec::new();
    let mut at = 8;
    while at < data.len() {
        let length =
            usize::try_from(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?)).ok()?;
        let kind: [u8; 4] = data.get(at + 4..at + 8)?.try_into().ok()?;
        let whole = data.get(at..at + 12 + length)?;
        chunks.push((kind, &whole[8..8 + length], whole));
        at += 12 + length;
        if &kind == b"IEND" {
            break;
        }
    }
    Some(chunks)
}

const PNG_TRACES: [&[u8; 4]; 5] = [b"tEXt", b"zTXt", b"iTXt", b"eXIf", b"tIME"];

/// Ce que dit un PNG au-delà de l'image.
pub fn png_traces(data: &[u8]) -> Option<Vec<String>> {
    let mut found = Vec::new();
    for (kind, body, _) in png_chunks(data)? {
        match &kind {
            b"tEXt" | b"zTXt" | b"iTXt" => {
                let key = String::from_utf8_lossy(body.split(|b| *b == 0).next().unwrap_or(&[]))
                    .into_owned();
                found.push(format!("texte caché « {key} »"));
            }
            b"eXIf" => found.extend(exif_traces(body).0),
            b"tIME" => found.push("date de dernière modification".into()),
            _ => {}
        }
    }
    found.dedup();
    Some(found)
}

/// Le PNG sans textes, EXIF ni date : l'image et ses informations d'affichage restent.
pub fn png_clean(data: &[u8]) -> Option<Vec<u8>> {
    let chunks = png_chunks(data)?;
    let mut out = data[..8].to_vec();
    for (kind, _, whole) in chunks {
        if !PNG_TRACES.contains(&&kind) {
            out.extend_from_slice(whole);
        }
    }
    Some(out)
}

// ---------------------------------------------------------------------------------------
// Word, Excel, PowerPoint
// ---------------------------------------------------------------------------------------

/// Valeur d'un élément XML simple (`<dc:creator>Kishan</dc:creator>`).
fn element(xml: &str, name: &str) -> Option<String> {
    let start = xml.find(&format!("<{name}"))?;
    let open_end = start + xml[start..].find('>')?;
    if xml[..open_end].ends_with('/') {
        return None;
    }
    let close = xml[open_end..].find(&format!("</{name}>"))? + open_end;
    let value = xml[open_end + 1..close].trim();
    (!value.is_empty()).then(|| value.to_owned())
}

/// Retire les éléments `names` (avec leur contenu) d'un XML simple.
fn without(xml: &str, names: &[&str]) -> String {
    let mut out = xml.to_owned();
    for name in names {
        while let Some(start) = out.find(&format!("<{name}")) {
            let Some(open_end) = out[start..].find('>').map(|e| start + e) else {
                break;
            };
            let end = if out[..open_end].ends_with('/') {
                open_end + 1
            } else if let Some(close) = out[open_end..].find(&format!("</{name}>")) {
                open_end + close + name.len() + 3
            } else {
                break;
            };
            out.replace_range(start..end, "");
        }
    }
    out
}

const CORE_LABELS: [(&str, &str); 6] = [
    ("dc:creator", "auteur"),
    ("cp:lastModifiedBy", "modifié en dernier par"),
    ("dc:title", "titre"),
    ("dc:subject", "sujet"),
    ("cp:keywords", "mots-clés"),
    ("dc:description", "commentaires"),
];
const APP_LABELS: [(&str, &str); 3] = [
    ("Company", "société"),
    ("Manager", "responsable"),
    ("Template", "modèle"),
];
const NEUTRAL_CORE: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:dcmitype=\"http://purl.org/dc/dcmitype/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"></cp:coreProperties>";
const NEUTRAL_CUSTOM: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/custom-properties\" xmlns:vt=\"http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes\"></Properties>";
/// Taille maximale d'une partie lue (un document normal est bien en dessous).
const MAX_PART: u64 = 200 * 1024 * 1024;

fn is_jpeg_part(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".jpg") || lower.ends_with(".jpeg")
}

fn read_part(file: &mut zip::read::ZipFile<'_, Cursor<&[u8]>>) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    file.take(MAX_PART).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// Ce que dit un document Office sur son auteur : propriétés, société, photos insérées.
pub fn office_traces(data: &[u8]) -> Option<Vec<String>> {
    let mut archive = zip::ZipArchive::new(Cursor::new(data)).ok()?;
    let mut found = Vec::new();
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).ok()?;
        let name = file.name().to_owned();
        match name.as_str() {
            "docProps/core.xml" | "docProps/app.xml" => {
                let xml = String::from_utf8_lossy(&read_part(&mut file)?).into_owned();
                let labels: &[(&str, &str)] = if name.ends_with("core.xml") {
                    &CORE_LABELS
                } else {
                    &APP_LABELS
                };
                for (tag, label) in labels {
                    if let Some(value) = element(&xml, tag) {
                        found.push(format!("{label} : {value}"));
                    }
                }
            }
            "docProps/custom.xml" => {
                let xml = String::from_utf8_lossy(&read_part(&mut file)?).into_owned();
                if xml.contains("<property") {
                    found.push("propriétés personnalisées".into());
                }
            }
            "word/comments.xml" => {
                found.push("commentaires de relecture (gardés : ils font partie du texte)".into());
            }
            _ if is_jpeg_part(&name) => {
                let bytes = read_part(&mut file)?;
                if jpeg_traces(&bytes)
                    .is_some_and(|t| t.iter().any(|l| l.starts_with("position GPS")))
                {
                    found.push(format!("photo insérée avec sa position GPS ({name})"));
                }
            }
            _ => {}
        }
    }
    Some(found)
}

/// Le document sans propriétés d'auteur, de société ni de modèle, les photos insérées
/// nettoyées, et toutes les dates du paquet ramenées au 1er janvier 1980. Le texte, les
/// tableaux et la mise en page ne changent pas.
pub fn office_clean(data: &[u8]) -> Option<Vec<u8>> {
    let mut archive = zip::ZipArchive::new(Cursor::new(data)).ok()?;
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default());
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).ok()?;
        let name = file.name().to_owned();
        if file.is_dir() {
            out.add_directory(name, options).ok()?;
            continue;
        }
        let bytes = read_part(&mut file)?;
        let cleaned: Vec<u8> = match name.as_str() {
            "docProps/core.xml" => NEUTRAL_CORE.as_bytes().to_vec(),
            "docProps/custom.xml" => NEUTRAL_CUSTOM.as_bytes().to_vec(),
            "docProps/app.xml" => without(
                &String::from_utf8_lossy(&bytes),
                &[
                    "Company",
                    "Manager",
                    "Template",
                    "TotalTime",
                    "HyperlinkBase",
                ],
            )
            .into_bytes(),
            _ if is_jpeg_part(&name) => jpeg_clean(&bytes).unwrap_or(bytes),
            _ => bytes,
        };
        out.start_file(name, options).ok()?;
        out.write_all(&cleaned).ok()?;
    }
    Some(out.finish().ok()?.into_inner())
}

// ---------------------------------------------------------------------------------------
// PDF : métadonnées XMP (les propriétés du document passent par PDFKit, dans `organizer-os`)
// ---------------------------------------------------------------------------------------

/// Le PDF contient-il un paquet XMP lisible (auteur, logiciel, historique) ?
pub fn pdf_has_xmp(data: &[u8]) -> bool {
    find(data, b"<x:xmpmeta", 0).is_some()
}

fn find(data: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    data.get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

/// Le PDF sans métadonnées XMP : les paquets XMP et les renvois `/Metadata n 0 R` sont
/// remplacés par des espaces, octet pour octet. Aucune position ne bouge, la table des
/// renvois reste juste et le document s'ouvre comme avant.
pub fn pdf_strip_xmp(data: &[u8]) -> Vec<u8> {
    let mut out = data.to_vec();
    let blank = |out: &mut Vec<u8>, start: usize, end: usize| {
        for b in &mut out[start..end] {
            *b = b' ';
        }
    };
    // Paquets XMP (« <?xpacket begin … <?xpacket end='w'?> », ou « <x:xmpmeta … </x:xmpmeta> »).
    let mut at = 0;
    while let Some(start) =
        find(&out, b"<?xpacket begin", at).or_else(|| find(&out, b"<x:xmpmeta", at))
    {
        let end = find(&out, b"<?xpacket end", start)
            .and_then(|e| find(&out, b"?>", e).map(|q| q + 2))
            .or_else(|| find(&out, b"</x:xmpmeta>", start).map(|e| e + 12));
        let Some(end) = end else {
            break;
        };
        blank(&mut out, start, end);
        at = end;
    }
    // Renvois « /Metadata 12 0 R ».
    let mut at = 0;
    while let Some(start) = find(&out, b"/Metadata", at) {
        let mut end = start + 9;
        let mut parts = 0;
        loop {
            while out.get(end).is_some_and(u8::is_ascii_whitespace) {
                end += 1;
            }
            let token = end;
            while out.get(end).is_some_and(|b| b.is_ascii_alphanumeric()) {
                end += 1;
            }
            let word = &out[token..end];
            parts += 1;
            match parts {
                1 | 2 if !word.is_empty() && word.iter().all(u8::is_ascii_digit) => continue,
                3 if word == b"R" => {
                    blank(&mut out, start, end);
                    break;
                }
                _ => break,
            }
        }
        at = start + 9;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un bloc EXIF grand boutiste : appareil, orientation 6, et un répertoire GPS
    /// (48° 51' 23.76" N, 2° 21' 7.92" E).
    pub(crate) fn exif_with_gps() -> Vec<u8> {
        let mut t = b"MM\0*\0\0\0\x08".to_vec();
        // IFD0 : 3 entrées (Make, Orientation, GPS).
        t.extend_from_slice(&[0, 3]);
        t.extend_from_slice(&[0x01, 0x0F, 0, 2, 0, 0, 0, 6, 0, 0, 0, 50]); // Make → 50
        t.extend_from_slice(&[0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0]); // Orientation 6
        t.extend_from_slice(&[0x88, 0x25, 0, 4, 0, 0, 0, 1, 0, 0, 0, 56]); // GPS → 56
        t.extend_from_slice(&[0, 0, 0, 0]);
        assert_eq!(t.len(), 50);
        t.extend_from_slice(b"Apple\0");
        // GPS IFD (56) : 4 entrées.
        t.extend_from_slice(&[0, 4]);
        t.extend_from_slice(&[0, 1, 0, 2, 0, 0, 0, 2, b'N', 0, 0, 0]);
        t.extend_from_slice(&[0, 2, 0, 5, 0, 0, 0, 3, 0, 0, 0, 110]);
        t.extend_from_slice(&[0, 3, 0, 2, 0, 0, 0, 2, b'E', 0, 0, 0]);
        t.extend_from_slice(&[0, 4, 0, 5, 0, 0, 0, 3, 0, 0, 0, 134]);
        t.extend_from_slice(&[0, 0, 0, 0]);
        assert_eq!(t.len(), 110);
        for (d, m, s) in [(48, 51, 2376), (2, 21, 792)] {
            for (a, b) in [(d, 1), (m, 1), (s, 100)] {
                t.extend_from_slice(&u32::to_be_bytes(a));
                t.extend_from_slice(&u32::to_be_bytes(b));
            }
        }
        t
    }

    pub(crate) fn jpeg_with(exif: &[u8]) -> Vec<u8> {
        let mut j = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 16];
        j.extend_from_slice(b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
        let mut app1 = b"Exif\0\0".to_vec();
        app1.extend_from_slice(exif);
        j.extend_from_slice(&[0xFF, 0xE1]);
        j.extend_from_slice(&u16::try_from(app1.len() + 2).unwrap_or(0).to_be_bytes());
        j.extend_from_slice(&app1);
        j.extend_from_slice(&[0xFF, 0xFE, 0, 7]);
        j.extend_from_slice(b"Kisha");
        j.extend_from_slice(&[0xFF, 0xDB, 0, 4, 1, 2]); // table (gardée)
        j.extend_from_slice(&[0xFF, 0xDA, 0, 2, 0x12, 0x34, 0xFF, 0x00, 0x56, 0xFF, 0xD9]);
        j.extend_from_slice(b"donnees ajoutees");
        j
    }

    #[test]
    fn a_photo_says_where_it_was_taken_and_its_copy_does_not() {
        let photo = jpeg_with(&exif_with_gps());
        let found = jpeg_traces(&photo).unwrap_or_default();
        assert!(
            found.contains(&"position GPS où la photo a été prise (48.85660, 2.35220)".into()),
            "{found:?}"
        );
        assert!(found.contains(&"appareil : Apple".into()));
        assert!(found.contains(&"commentaire caché".into()));
        assert!(found.contains(&"données ajoutées après l'image".into()));

        let clean = jpeg_clean(&photo).unwrap_or_default();
        assert_eq!(jpeg_traces(&clean), Some(Vec::new()));
        // L'orientation reste (photo en portrait), l'image et ses tables aussi.
        let (segments, scan) = jpeg_segments(&clean).unwrap_or_default();
        let exif = segments
            .iter()
            .find(|(m, _)| *m == 0xE1)
            .map(|(_, p)| &p[6..]);
        assert_eq!(exif.map(|e| exif_traces(e).1), Some(Some(6)));
        assert!(segments.iter().any(|(m, _)| *m == 0xDB));
        assert!(clean[scan..].ends_with(&[0xFF, 0x00, 0x56, 0xFF, 0xD9]));
        assert_eq!(jpeg_clean(b"pas un jpeg"), None);
    }

    #[test]
    fn xmp_metadata_is_blanked_without_moving_anything() {
        let pdf = b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R /Metadata 5 0 R >>\nendobj\n\
                    5 0 obj\n<< /Type /Metadata /Length 60 >>\nstream\n<?xpacket begin=\"\"?><x:xmpmeta><dc:creator>Kishan</dc:creator></x:xmpmeta><?xpacket end=\"w\"?>\nendstream";
        assert!(pdf_has_xmp(pdf));
        let clean = pdf_strip_xmp(pdf);
        assert_eq!(clean.len(), pdf.len());
        assert!(!pdf_has_xmp(&clean));
        let text = String::from_utf8_lossy(&clean);
        assert!(!text.contains("Kishan") && !text.contains("/Metadata 5"));
        assert!(
            text.contains("/Type /Metadata"),
            "le dictionnaire du flux reste valide"
        );
        assert!(text.contains("<< /Type /Catalog /Pages 2 0 R"));
    }

    #[test]
    fn a_png_loses_its_hidden_texts_only() {
        let chunk = |kind: &[u8; 4], body: &[u8]| {
            let mut c = u32::try_from(body.len())
                .unwrap_or(0)
                .to_be_bytes()
                .to_vec();
            c.extend_from_slice(kind);
            c.extend_from_slice(body);
            c.extend_from_slice(&[0, 0, 0, 0]);
            c
        };
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend(chunk(b"IHDR", &[0; 13]));
        png.extend(chunk(b"tEXt", b"Author\0Kishan"));
        png.extend(chunk(b"IDAT", b"pixels"));
        png.extend(chunk(b"IEND", b""));
        assert_eq!(
            png_traces(&png),
            Some(vec!["texte caché « Author »".into()])
        );
        let clean = png_clean(&png).unwrap_or_default();
        assert_eq!(png_traces(&clean), Some(Vec::new()));
        assert!(clean.windows(6).any(|w| w == b"pixels"));
        assert_eq!(clean.len(), png.len() - 25);
    }

    #[test]
    fn an_office_document_loses_its_author_but_not_its_text()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("[Content_Types].xml", options)?;
        zip.write_all(b"<Types/>")?;
        zip.start_file("docProps/core.xml", options)?;
        zip.write_all(b"<cp:coreProperties><dc:creator>Kishan Patel</dc:creator><cp:lastModifiedBy>Kishan</cp:lastModifiedBy><dc:title/></cp:coreProperties>")?;
        zip.start_file("docProps/app.xml", options)?;
        zip.write_all(b"<Properties><Company>IUT</Company><Pages>2</Pages><Template>Normal.dotm</Template></Properties>")?;
        zip.start_file("word/document.xml", options)?;
        zip.write_all(b"<w:document>Lettre de motivation</w:document>")?;
        zip.start_file("word/media/image1.jpg", options)?;
        zip.write_all(&jpeg_with(&exif_with_gps()))?;
        let docx = zip.finish()?.into_inner();

        let found = office_traces(&docx).unwrap_or_default();
        for expected in [
            "auteur : Kishan Patel",
            "modifié en dernier par : Kishan",
            "société : IUT",
            "modèle : Normal.dotm",
            "photo insérée avec sa position GPS (word/media/image1.jpg)",
        ] {
            assert!(
                found.contains(&expected.to_owned()),
                "{expected} : {found:?}"
            );
        }
        let clean = office_clean(&docx).unwrap_or_default();
        assert_eq!(office_traces(&clean), Some(Vec::new()));
        let mut archive = zip::ZipArchive::new(Cursor::new(clean.as_slice()))?;
        let mut text = String::new();
        archive
            .by_name("word/document.xml")?
            .read_to_string(&mut text)?;
        assert_eq!(text, "<w:document>Lettre de motivation</w:document>");
        let mut app = String::new();
        archive
            .by_name("docProps/app.xml")?
            .read_to_string(&mut app)?;
        assert_eq!(app, "<Properties><Pages>2</Pages></Properties>");
        Ok(())
    }
}
