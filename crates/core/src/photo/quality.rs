//! Suggestions sur la qualité d'une photo (SPEC-photo §2.4) : netteté (P7), exposition (P9),
//! yeux fermés (P10). Ce ne sont **que des suggestions** : rien n'est jamais rejeté
//! automatiquement. Chaque résultat dit pourquoi (score, seuil, zone analysée).
//!
//! L'analyse porte sur l'aperçu JPEG intégré (réduit à 1024 px de côté), en niveaux de gris.

use serde::{Deserialize, Serialize};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

/// Image en niveaux de gris (une valeur de 0 à 255 par pixel, ligne par ligne).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gray {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl Gray {
    fn at(&self, x: usize, y: usize) -> f64 {
        f64::from(self.pixels[y * self.width + x])
    }
}

/// Décode un JPEG (l'aperçu fourni par le système) en niveaux de gris.
pub fn decode_gray(jpeg: &[u8]) -> Result<Gray, String> {
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::Luma);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(jpeg), options);
    let pixels = decoder
        .decode()
        .map_err(|e| format!("aperçu illisible : {e}"))?;
    let (width, height) = decoder.dimensions().ok_or("aperçu sans dimensions")?;
    if pixels.len() != width * height {
        return Err("aperçu en niveaux de gris inattendu".into());
    }
    Ok(Gray {
        width,
        height,
        pixels,
    })
}

/// Rectangle en pixels de l'image analysée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

/// Un visage détecté (par Vision sur macOS), en coordonnées **normalisées** 0..1, origine en
/// haut à gauche, avec le contour des yeux s'il est connu.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FaceBox {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub left_eye: Vec<(f64, f64)>,
    pub right_eye: Vec<(f64, f64)>,
}

/// Zone sur laquelle la netteté a été mesurée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Zone {
    /// Les yeux du plus grand visage.
    Eyes,
    /// Le plus grand visage.
    Face,
    /// La zone la plus nette de l'image, case d'une grille 8 × 8 (pas de visage).
    Detailed,
}

/// Netteté mesurée.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Sharpness {
    /// Variance de la dérivée seconde dans la direction la plus floue, sur la zone (plus
    /// c'est haut, plus c'est net).
    pub score: f64,
    pub zone: Zone,
    pub rect: Rect,
}

/// Seuil par défaut sous lequel une photo est « possiblement floue » (réglable). Calibré sur
/// le jeu de test (`crates/core/tests/photo.rs`, P7) : voir PLAN §10.4.
pub const DEFAULT_BLUR_THRESHOLD: f64 = 15.0;

/// Lissage 3×3 (noyau binomial) : le bruit fin des hauts ISO ne passe plus pour du détail.
fn smooth(img: &Gray) -> Vec<f64> {
    let (w, h) = (img.width, img.height);
    let mut out = vec![0.0; w * h];
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let mut sum = 0.0;
            for (dy, row) in [[1.0, 2.0, 1.0], [2.0, 4.0, 2.0], [1.0, 2.0, 1.0]]
                .iter()
                .enumerate()
            {
                for (dx, k) in row.iter().enumerate() {
                    sum += k * img.at(x + dx - 1, y + dy - 1);
                }
            }
            out[y * w + x] = sum / 16.0;
        }
    }
    out
}

/// Netteté directionnelle de l'image lissée dans `rect` : variance de la dérivée seconde
/// horizontale et de la verticale, et l'on garde **la plus faible**. Un flou de bougé efface
/// les détails dans le sens du mouvement seulement : la direction la plus floue le révèle,
/// là où un laplacien global (somme des deux) resterait élevé.
fn laplacian_variance(smoothed: &[f64], width: usize, height: usize, rect: Rect) -> f64 {
    let (x0, y0) = (rect.x.max(2), rect.y.max(2));
    let x1 = (rect.x + rect.w).min(width.saturating_sub(2));
    let y1 = (rect.y + rect.h).min(height.saturating_sub(2));
    let (mut xx, mut yy) = (Vec::new(), Vec::new());
    for y in y0..y1 {
        for x in x0..x1 {
            let c = 2.0 * smoothed[y * width + x];
            xx.push(smoothed[y * width + x - 1] + smoothed[y * width + x + 1] - c);
            yy.push(smoothed[(y - 1) * width + x] + smoothed[(y + 1) * width + x] - c);
        }
    }
    let variance = |values: &[f64]| {
        if values.is_empty() {
            return 0.0;
        }
        let n = values.len() as f64;
        let mean = values.iter().sum::<f64>() / n;
        values.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / n
    };
    variance(&xx).min(variance(&yy))
}

fn to_pixels(img: &Gray, x: f64, y: f64, w: f64, h: f64) -> Rect {
    let clamp = |v: f64| v.clamp(0.0, 1.0);
    let (x0, y0) = (clamp(x), clamp(y));
    let (x1, y1) = (clamp(x + w), clamp(y + h));
    let px = |v: f64, size: usize| (v * size as f64) as usize;
    Rect {
        x: px(x0, img.width),
        y: px(y0, img.height),
        w: px(x1, img.width).saturating_sub(px(x0, img.width)).max(1),
        h: px(y1, img.height).saturating_sub(px(y0, img.height)).max(1),
    }
}

/// Rectangle englobant les deux yeux, agrandi de moitié (les paupières, les cils).
fn eyes_rect(img: &Gray, face: &FaceBox) -> Option<Rect> {
    let points: Vec<&(f64, f64)> = face.left_eye.iter().chain(&face.right_eye).collect();
    if points.len() < 4 {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (1.0f64, 1.0f64, 0.0f64, 0.0f64);
    for (x, y) in points {
        x0 = x0.min(*x);
        y0 = y0.min(*y);
        x1 = x1.max(*x);
        y1 = y1.max(*y);
    }
    let (w, h) = ((x1 - x0).max(0.01), (y1 - y0).max(0.01));
    Some(to_pixels(
        img,
        x0 - w * 0.25,
        y0 - h * 0.5,
        w * 1.5,
        h * 2.0,
    ))
}

/// Netteté de la photo, mesurée sur les yeux ou le visage s'ils sont connus (un arrière-plan
/// volontairement flou ne pénalise pas), sinon sur la zone la plus détaillée (grille 8 × 8).
pub fn sharpness(img: &Gray, faces: &[FaceBox]) -> Sharpness {
    let smoothed = smooth(img);
    let largest = faces
        .iter()
        .max_by(|a, b| (a.w * a.h).total_cmp(&(b.w * b.h)));
    let (zone, rect) = match largest {
        Some(face) => match eyes_rect(img, face) {
            Some(rect) if rect.w >= 8 && rect.h >= 4 => (Zone::Eyes, rect),
            _ => (Zone::Face, to_pixels(img, face.x, face.y, face.w, face.h)),
        },
        None => {
            // Sans visage : la case la plus nette d'une grille 8 × 8, là où le photographe a
            // fait la mise au point. Une photo floue partout n'a aucune case nette.
            let (tw, th) = ((img.width / 8).max(1), (img.height / 8).max(1));
            let mut best = (
                f64::MIN,
                Rect {
                    x: 0,
                    y: 0,
                    w: img.width,
                    h: img.height,
                },
            );
            for ty in 0..8 {
                for tx in 0..8 {
                    let rect = Rect {
                        x: tx * tw,
                        y: ty * th,
                        w: tw,
                        h: th,
                    };
                    let score = laplacian_variance(&smoothed, img.width, img.height, rect);
                    if score > best.0 {
                        best = (score, rect);
                    }
                }
            }
            return Sharpness {
                score: best.0.max(0.0),
                zone: Zone::Detailed,
                rect: best.1,
            };
        }
    };
    Sharpness {
        score: laplacian_variance(&smoothed, img.width, img.height, rect),
        zone,
        rect,
    }
}

// --- P8 : empreinte visuelle (rafales) ---------------------------------------------------

/// Empreinte visuelle « dHash » 64 bits : l'image réduite à 9 × 8 cases, un bit par case
/// selon que la luminosité monte ou descend vers la droite. Deux photos d'une même rafale ont
/// des empreintes proches (peu de bits différents).
pub fn dhash(img: &Gray) -> u64 {
    let cell = |cx: usize, cy: usize| -> f64 {
        let (x0, x1) = (
            cx * img.width / 9,
            ((cx + 1) * img.width / 9).max(cx * img.width / 9 + 1),
        );
        let (y0, y1) = (
            cy * img.height / 8,
            ((cy + 1) * img.height / 8).max(cy * img.height / 8 + 1),
        );
        let mut sum = 0.0;
        let mut n = 0.0;
        for y in y0..y1.min(img.height) {
            for x in x0..x1.min(img.width) {
                sum += img.at(x, y);
                n += 1.0;
            }
        }
        if n > 0.0 { sum / n } else { 0.0 }
    };
    let mut hash = 0u64;
    for y in 0..8 {
        for x in 0..8 {
            hash = (hash << 1) | u64::from(cell(x, y) < cell(x + 1, y));
        }
    }
    hash
}

/// Nombre de bits différents entre deux empreintes (0 : identiques visuellement).
pub fn distance(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

/// Écart maximal entre deux photos consécutives d'une rafale, en secondes.
pub const BURST_MAX_GAP_SECS: f64 = 1.5;
/// Différence visuelle maximale (bits sur 64) entre deux photos consécutives d'une rafale.
pub const BURST_MAX_DISTANCE: u32 = 14;

/// Ce qu'il faut savoir d'une photo pour la ranger dans une rafale.
#[derive(Debug, Clone, PartialEq)]
pub struct BurstCandidate {
    pub id: String,
    /// Heure de prise de vue en secondes (avec la fraction), si l'appareil l'a notée.
    pub taken: Option<f64>,
    pub dhash: u64,
    pub sharpness: f64,
    pub eyes_closed: bool,
}

/// Une rafale : des photos prises à quelques instants et visuellement proches, avec la
/// meilleure suggérée (la plus nette, yeux ouverts d'abord). Simple suggestion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Burst {
    pub members: Vec<String>,
    pub best: String,
}

/// Regroupe les rafales (au moins deux photos) dans l'ordre de prise de vue.
pub fn bursts(mut photos: Vec<BurstCandidate>) -> Vec<Burst> {
    photos.retain(|p| p.taken.is_some());
    photos.sort_by(|a, b| a.taken.unwrap_or(0.0).total_cmp(&b.taken.unwrap_or(0.0)));
    let mut groups: Vec<Vec<BurstCandidate>> = Vec::new();
    for photo in photos {
        let joins = groups.last().and_then(|g| g.last()).is_some_and(|last| {
            photo.taken.unwrap_or(0.0) - last.taken.unwrap_or(0.0) <= BURST_MAX_GAP_SECS
                && distance(photo.dhash, last.dhash) <= BURST_MAX_DISTANCE
        });
        match groups.last_mut() {
            Some(group) if joins => group.push(photo),
            _ => groups.push(vec![photo]),
        }
    }
    groups
        .into_iter()
        .filter(|g| g.len() >= 2)
        .map(|group| {
            let best = group
                .iter()
                .max_by(|a, b| {
                    (!a.eyes_closed, a.sharpness)
                        .partial_cmp(&(!b.eyes_closed, b.sharpness))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|p| p.id.clone())
                .unwrap_or_default();
            Burst {
                members: group.into_iter().map(|p| p.id).collect(),
                best,
            }
        })
        .collect()
}

/// « AAAA:MM:JJ HH:MM:SS » + fraction (EXIF) → secondes depuis 1970 (heure de l'appareil,
/// sans fuseau : seules les différences comptent).
pub fn exif_seconds(taken: &str, subsec: Option<&str>) -> Option<f64> {
    let digits: Vec<i64> = taken
        .split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .filter_map(|p| p.parse().ok())
        .collect();
    let [year, month, day, hour, minute, second] = digits.get(..6)?.try_into().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Jours depuis 1970 (algorithme civil de H. Hinnant, comme `exec::civil_date` à l'envers).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let fraction = subsec
        .and_then(|s| format!("0.{}", s.trim()).parse::<f64>().ok())
        .unwrap_or(0.0);
    Some((days * 86_400 + hour * 3600 + minute * 60 + second) as f64 + fraction)
}

// --- P9 : exposition ------------------------------------------------------------------------

/// Part de pixels cramés (≥ 250) ou bouchés (≤ 5), et histogramme réduit à 64 classes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Exposure {
    /// Part (0..1) des pixels à 250 ou plus.
    pub clipped_high: f64,
    /// Part (0..1) des pixels à 5 ou moins.
    pub clipped_low: f64,
    /// Histogramme de la luminosité, 64 classes, en part (0..1) des pixels.
    pub histogram: Vec<f64>,
}

/// Au-delà de cette part de pixels à 250 ou plus : « possiblement cramée ».
pub const DEFAULT_HIGHLIGHT_LIMIT: f64 = 0.02;
/// Au-delà de cette part de pixels à 5 ou moins : « possiblement bouchée ».
pub const DEFAULT_SHADOW_LIMIT: f64 = 0.05;

pub fn exposure(img: &Gray) -> Exposure {
    let total = img.pixels.len().max(1) as f64;
    let mut bins = [0usize; 64];
    let (mut high, mut low) = (0usize, 0usize);
    for &p in &img.pixels {
        bins[usize::from(p) / 4] += 1;
        high += usize::from(p >= 250);
        low += usize::from(p <= 5);
    }
    Exposure {
        clipped_high: high as f64 / total,
        clipped_low: low as f64 / total,
        histogram: bins.iter().map(|&b| b as f64 / total).collect(),
    }
}

// --- P10 : yeux fermés ------------------------------------------------------------------------

/// Ouverture d'un œil : hauteur / largeur de son contour, en pixels (un œil ouvert ≈ 0,3,
/// fermé ≈ 0,1). `None` si le contour est trop petit pour juger.
pub fn eye_openness(points: &[(f64, f64)], width: usize, height: usize) -> Option<f64> {
    if points.len() < 4 {
        return None;
    }
    let xs = points.iter().map(|p| p.0 * width as f64);
    let ys = points.iter().map(|p| p.1 * height as f64);
    let (x0, x1) = xs.fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)));
    let (y0, y1) = ys.fold((f64::MAX, f64::MIN), |(a, b), y| (a.min(y), b.max(y)));
    let eye_width = x1 - x0;
    if eye_width < 6.0 {
        return None;
    }
    Some((y1 - y0) / eye_width)
}

/// Sous cette ouverture (les deux yeux), un visage a « les yeux fermés ? ».
pub const DEFAULT_CLOSED_EYES: f64 = 0.16;

/// Vrai si l'un des visages assez grands a les deux yeux fermés.
pub fn eyes_closed(faces: &[FaceBox], width: usize, height: usize) -> bool {
    faces.iter().any(|face| {
        match (
            eye_openness(&face.left_eye, width, height),
            eye_openness(&face.right_eye, width, height),
        ) {
            (Some(left), Some(right)) => left < DEFAULT_CLOSED_EYES && right < DEFAULT_CLOSED_EYES,
            _ => false,
        }
    })
}

/// Ce que l'analyse a trouvé sur une photo. Ce ne sont que des suggestions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Analysis {
    /// Taille de l'image analysée (la zone de netteté y est exprimée en pixels).
    pub width: usize,
    pub height: usize,
    pub sharpness: Sharpness,
    /// Nombre de visages détectés.
    pub faces: usize,
    /// Empreinte visuelle (rafales, P8).
    #[serde(default)]
    pub dhash: u64,
    /// Heure de prise de vue en secondes, avec la fraction (rafales, P8).
    #[serde(default)]
    pub taken: Option<f64>,
    /// Exposition (P9).
    #[serde(default)]
    pub exposure: Option<Exposure>,
    /// Yeux fermés sur un visage (P10).
    #[serde(default)]
    pub eyes_closed: bool,
}

/// Analyse un aperçu JPEG : netteté (P7), empreinte (P8), exposition (P9), yeux (P10).
pub fn analyze(jpeg: &[u8], faces: &[FaceBox], taken: Option<f64>) -> Result<Analysis, String> {
    let gray = decode_gray(jpeg)?;
    Ok(Analysis {
        width: gray.width,
        height: gray.height,
        sharpness: sharpness(&gray, faces),
        faces: faces.len(),
        dhash: dhash(&gray),
        taken,
        exposure: Some(exposure(&gray)),
        eyes_closed: eyes_closed(faces, gray.width, gray.height),
    })
}

// --- P12 : vidéos -------------------------------------------------------------------------

/// Sous cette durée, un clip est suggéré comme « déclenchement accidentel ? » (réglable).
pub const DEFAULT_SHORT_CLIP_SECS: f64 = 2.0;

/// Vrai si la vidéo dure moins que `limit` secondes.
pub fn short_clip(duration_secs: Option<f64>, limit: f64) -> bool {
    duration_secs.is_some_and(|d| d < limit)
}

/// Groupes de fichiers **identiques** (même taille, puis même empreinte BLAKE3) : seuls les
/// fichiers de même taille sont lus, donc presque jamais une vidéo entière.
pub fn identical_groups(files: &[(std::path::PathBuf, u64)]) -> Vec<Vec<std::path::PathBuf>> {
    let mut by_size: std::collections::BTreeMap<u64, Vec<&std::path::PathBuf>> =
        std::collections::BTreeMap::new();
    for (path, size) in files {
        if *size > 0 {
            by_size.entry(*size).or_default().push(path);
        }
    }
    let mut groups = Vec::new();
    for same_size in by_size.into_values().filter(|g| g.len() > 1) {
        let mut by_hash: std::collections::BTreeMap<String, Vec<std::path::PathBuf>> =
            std::collections::BTreeMap::new();
        for path in same_size {
            if let Ok(hash) = crate::exec::file_hash(path) {
                by_hash.entry(hash).or_default().push(path.clone());
            }
        }
        groups.extend(by_hash.into_values().filter(|g| g.len() > 1));
    }
    groups
}
