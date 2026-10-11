//! AVFoundation (macOS) : métadonnées des vidéos et images extraites pour l'aperçu au survol.
//! La vidéo est seulement lue. Les API synchrones utilisées sont marquées « dépréciées » par
//! Apple au profit d'API asynchrones, mais restent disponibles ; elles suffisent ici (un fil
//! à part, une vidéo à la fois).
#![allow(unsafe_code, deprecated)]

use std::path::Path;

use objc2_av_foundation::{AVAssetImageGenerator, AVMediaTypeVideo, AVURLAsset};
use objc2_core_foundation::CGSize;
use objc2_core_media::{CMFormatDescription, CMTime};
use objc2_foundation::NSURL;

use crate::VideoInfo;

fn asset(path: &Path) -> Result<objc2::rc::Retained<AVURLAsset>, String> {
    let url = NSURL::from_file_path(path).ok_or("chemin illisible")?;
    // SAFETY: URL de fichier valide ; pas d'options.
    Ok(unsafe { AVURLAsset::URLAssetWithURL_options(&url, None) })
}

fn fourcc(code: u32) -> String {
    code.to_be_bytes()
        .iter()
        .map(|b| {
            if b.is_ascii_graphic() {
                char::from(*b)
            } else {
                ' '
            }
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

pub fn video_info(path: &Path) -> Result<VideoInfo, String> {
    let asset = asset(path)?;
    // SAFETY: lectures de propriétés d'un AVURLAsset valide.
    let duration = unsafe { asset.duration().seconds() };
    // SAFETY: constante d'AVFoundation.
    let video_type = unsafe { AVMediaTypeVideo }.ok_or("AVFoundation indisponible")?;
    // SAFETY: AVURLAsset valide, type de média du système.
    let tracks = unsafe { asset.tracksWithMediaType(video_type) };
    let mut info = VideoInfo {
        duration_secs: duration.is_finite().then_some(duration),
        ..VideoInfo::default()
    };
    if tracks.count() > 0 {
        let track = tracks.objectAtIndex(0);
        // SAFETY: lectures de propriétés d'une piste vidéo valide.
        let (size, fps, formats) = unsafe {
            (
                track.naturalSize(),
                track.nominalFrameRate(),
                track.formatDescriptions(),
            )
        };
        info.width = Some(size.width.abs().round() as u32);
        info.height = Some(size.height.abs().round() as u32);
        info.fps = (fps > 0.0).then_some(f64::from(fps));
        if formats.count() > 0 {
            let first = formats.objectAtIndex(0);
            // SAFETY: les descriptions de format d'une piste AVFoundation sont des
            // CMFormatDescription (documentation d'AVAssetTrack.formatDescriptions).
            let description: &CMFormatDescription = unsafe {
                &*((&*first as *const objc2::runtime::AnyObject).cast::<CMFormatDescription>())
            };
            // SAFETY: lecture du sous-type d'une description de format valide.
            info.codec = Some(fourcc(unsafe { description.media_sub_type() }));
        }
    }
    Ok(info)
}

pub fn video_frames(path: &Path, count: usize, max_px: f64) -> Result<Vec<Vec<u8>>, String> {
    let asset = asset(path)?;
    // SAFETY: AVURLAsset valide.
    let duration = unsafe { asset.duration().seconds() };
    if !duration.is_finite() || duration <= 0.0 {
        return Err("vidéo sans durée lisible".into());
    }
    // SAFETY: générateur d'images sur un AVURLAsset valide ; réglages de taille et
    // d'orientation (vidéo tournée) avant toute demande d'image.
    let generator = unsafe {
        let generator = AVAssetImageGenerator::assetImageGeneratorWithAsset(&asset);
        generator.setAppliesPreferredTrackTransform(true);
        generator.setMaximumSize(CGSize {
            width: max_px,
            height: max_px,
        });
        generator
    };
    let mut frames = Vec::new();
    for i in 0..count.max(1) {
        let at = duration * (i as f64 + 0.5) / count.max(1) as f64;
        // SAFETY: temps construit par CoreMedia ; `actual_time` peut être nul.
        let image = unsafe {
            let time = CMTime::with_seconds(at, 600);
            generator.copyCGImageAtTime_actualTime_error(time, std::ptr::null_mut())
        };
        match image {
            Ok(image) => frames.push(crate::imageio::encode_jpeg(&image, 0.8)?),
            Err(error) => {
                return Err(format!(
                    "image de la vidéo illisible : {}",
                    error.localizedDescription()
                ));
            }
        }
    }
    Ok(frames)
}
