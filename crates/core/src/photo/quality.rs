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

/// Ce que l'analyse a trouvé sur une photo. Les champs s'ajoutent incrément par incrément
/// (P8 rafales, P9 exposition, P10 yeux) ; un champ absent n'a pas été mesuré.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Analysis {
    /// Taille de l'image analysée (la zone de netteté y est exprimée en pixels).
    pub width: usize,
    pub height: usize,
    pub sharpness: Sharpness,
    /// Nombre de visages détectés.
    pub faces: usize,
}

/// Analyse un aperçu JPEG (P7 : netteté sur les yeux, le visage ou la zone la plus nette).
pub fn analyze(jpeg: &[u8], faces: &[FaceBox]) -> Result<Analysis, String> {
    let gray = decode_gray(jpeg)?;
    Ok(Analysis {
        width: gray.width,
        height: gray.height,
        sharpness: sharpness(&gray, faces),
        faces: faces.len(),
    })
}
