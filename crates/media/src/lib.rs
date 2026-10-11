//! Espace Photographe : lecture des photos par les outils du système (PLAN §10.2).
//!
//! Sur macOS, ImageIO lit l'**aperçu JPEG intégré** des RAW (Sony ARW, Canon CR3, Nikon NEF,
//! Fujifilm RAF, DNG…) sans développer le fichier, et ses métadonnées EXIF. Aucune photo
//! n'est modifiée : les fichiers sont ouverts en lecture seule par le système.
//! Ailleurs, ces fonctions répondent « indisponible ».

#[cfg(target_os = "macos")]
mod avfoundation;
#[cfg(target_os = "macos")]
mod imageio;
#[cfg(target_os = "macos")]
mod vision;

use std::path::Path;

/// Ce que l'appareil a noté à la prise de vue.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PhotoInfo {
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// « AAAA:MM:JJ HH:MM:SS » (EXIF DateTimeOriginal, heure de l'appareil).
    pub taken: Option<String>,
    /// Fraction de seconde (EXIF SubsecTimeOriginal), pour ordonner une rafale.
    pub subsec: Option<String>,
    pub make: Option<String>,
    pub model: Option<String>,
    pub lens: Option<String>,
    pub iso: Option<f64>,
    pub exposure_secs: Option<f64>,
    pub f_number: Option<f64>,
    pub focal_mm: Option<f64>,
    /// Orientation EXIF (1 à 8).
    pub orientation: Option<u32>,
}

/// Un visage, en coordonnées normalisées 0..1 de l'image (origine en haut à gauche), avec
/// le contour de chaque œil quand Vision l'a trouvé.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Face {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub left_eye: Vec<(f64, f64)>,
    pub right_eye: Vec<(f64, f64)>,
}

/// Visages d'une image JPEG (l'aperçu), détectés localement par Vision. Rien n'est envoyé.
pub fn faces(jpeg: &[u8]) -> Result<Vec<Face>, String> {
    #[cfg(target_os = "macos")]
    {
        vision::faces(jpeg)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = jpeg;
        Ok(Vec::new())
    }
}

/// Aperçu JPEG de `path`, côté long d'au plus `max_px`, orientation appliquée. Pour un RAW,
/// c'est l'aperçu intégré par l'appareil (rapide) ; s'il n'y en a pas, l'image est décodée.
pub fn preview_jpeg(path: &Path, max_px: u32, quality: f64) -> Result<Vec<u8>, String> {
    #[cfg(target_os = "macos")]
    {
        imageio::preview_jpeg(path, max_px, quality)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (path, max_px, quality);
        Err("aperçu disponible sur macOS uniquement pour l'instant".into())
    }
}

/// Métadonnées de prise de vue de `path`.
pub fn photo_info(path: &Path) -> Result<PhotoInfo, String> {
    #[cfg(target_os = "macos")]
    {
        imageio::photo_info(path)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        Err("métadonnées disponibles sur macOS uniquement pour l'instant".into())
    }
}

/// Ce qu'une vidéo dit d'elle-même.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VideoInfo {
    pub duration_secs: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    /// Code du format (« avc1 », « hvc1 », « apcn »…).
    pub codec: Option<String>,
}

/// Durée, résolution, cadence et format d'une vidéo (lue seulement).
pub fn video_info(path: &Path) -> Result<VideoInfo, String> {
    #[cfg(target_os = "macos")]
    {
        avfoundation::video_info(path)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        Err("vidéos disponibles sur macOS uniquement pour l'instant".into())
    }
}

/// `count` images JPEG réparties dans la vidéo (aperçu au survol), côté long ≤ `max_px`.
pub fn video_frames(path: &Path, count: usize, max_px: f64) -> Result<Vec<Vec<u8>>, String> {
    #[cfg(target_os = "macos")]
    {
        avfoundation::video_frames(path, count, max_px)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (path, count, max_px);
        Err("vidéos disponibles sur macOS uniquement pour l'instant".into())
    }
}
