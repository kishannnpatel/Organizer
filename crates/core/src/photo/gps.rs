//! Retrait de la position GPS d'une **copie** JPEG (export, SPEC-photo §2.7). L'original
//! n'est jamais touché : on travaille sur les octets en mémoire, puis la copie est écrite.
//!
//! - EXIF : le dossier GPS (pointé par la balise 0x8825) est vidé : ses entrées et les valeurs
//!   qu'elles désignent (latitude, longitude…) sont remplacées par des zéros, et il annonce
//!   zéro entrée. La structure du fichier ne bouge pas (aucun décalage à recalculer).
//! - XMP : un bloc XMP qui contient une position (`exif:GPS…`) est retiré de la copie.

fn u16_at(bytes: &[u8], at: usize, little: bool) -> Option<u16> {
    let b = bytes.get(at..at + 2)?;
    Some(if little {
        u16::from_le_bytes([b[0], b[1]])
    } else {
        u16::from_be_bytes([b[0], b[1]])
    })
}

fn u32_at(bytes: &[u8], at: usize, little: bool) -> Option<u32> {
    let b = bytes.get(at..at + 4)?;
    Some(if little {
        u32::from_le_bytes([b[0], b[1], b[2], b[3]])
    } else {
        u32::from_be_bytes([b[0], b[1], b[2], b[3]])
    })
}

fn type_size(kind: u16) -> usize {
    match kind {
        3 | 8 => 2,
        4 | 9 | 11 => 4,
        5 | 10 | 12 => 8,
        _ => 1,
    }
}

/// Vide le dossier GPS d'un bloc TIFF (EXIF). Renvoie vrai s'il y en avait un.
fn clear_gps(tiff: &mut [u8]) -> bool {
    let little = match tiff.get(0..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return false,
    };
    let Some(ifd0) = u32_at(tiff, 4, little).map(|o| o as usize) else {
        return false;
    };
    let Some(count) = u16_at(tiff, ifd0, little) else {
        return false;
    };
    let mut gps_offset = None;
    for i in 0..usize::from(count) {
        let entry = ifd0 + 2 + i * 12;
        if u16_at(tiff, entry, little) == Some(0x8825) {
            gps_offset = u32_at(tiff, entry + 8, little).map(|o| o as usize);
        }
    }
    let Some(gps) = gps_offset else {
        return false;
    };
    let Some(entries) = u16_at(tiff, gps, little) else {
        return false;
    };
    for i in 0..usize::from(entries) {
        let entry = gps + 2 + i * 12;
        let (Some(kind), Some(n)) = (
            u16_at(tiff, entry + 2, little),
            u32_at(tiff, entry + 4, little),
        ) else {
            continue;
        };
        let size = type_size(kind).saturating_mul(n as usize);
        if size > 4
            && let Some(at) = u32_at(tiff, entry + 8, little).map(|o| o as usize)
            && let Some(values) = tiff.get_mut(at..at.saturating_add(size))
        {
            values.fill(0);
        }
        if let Some(raw) = tiff.get_mut(entry..entry + 12) {
            raw.fill(0);
        }
    }
    if let Some(n) = tiff.get_mut(gps..gps + 2) {
        n.fill(0);
    }
    true
}

/// Copie de `jpeg` sans position GPS ; le booléen dit s'il y en avait une.
pub fn strip_gps_jpeg(jpeg: &[u8]) -> Result<(Vec<u8>, bool), String> {
    if !jpeg.starts_with(&[0xFF, 0xD8]) {
        return Err("pas un JPEG".into());
    }
    let mut out = Vec::with_capacity(jpeg.len());
    out.extend_from_slice(&jpeg[..2]);
    let mut at = 2;
    let mut had_gps = false;
    while at + 4 <= jpeg.len() && jpeg[at] == 0xFF {
        let marker = jpeg[at + 1];
        // Début des données de l'image (SOS) : tout le reste est recopié tel quel.
        if marker == 0xDA {
            break;
        }
        let length = usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
        let end = at + 2 + length;
        if length < 2 || end > jpeg.len() {
            return Err("JPEG abîmé".into());
        }
        let mut segment = jpeg[at..end].to_vec();
        if marker == 0xE1 && segment.get(4..10) == Some(b"Exif\0\0") {
            had_gps |= clear_gps(&mut segment[10..]);
        }
        let xmp_with_gps = marker == 0xE1
            && segment.get(4..33) == Some(b"http://ns.adobe.com/xap/1.0/\0")
            && segment.windows(8).any(|w| w == b"exif:GPS");
        if xmp_with_gps {
            had_gps = true;
        } else {
            out.extend_from_slice(&segment);
        }
        at = end;
    }
    out.extend_from_slice(&jpeg[at..]);
    Ok((out, had_gps))
}
