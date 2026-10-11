//! Lecture par les outils du système, sur des images générées dans un dossier temporaire.
#![cfg(target_os = "macos")]

use std::path::Path;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// BMP 24 bits non compressé : le format le plus simple que macOS sait lire.
fn write_bmp(path: &Path, width: u32, height: u32) -> std::io::Result<()> {
    let row = (width * 3).div_ceil(4) * 4;
    let size = 54 + row * height;
    let mut bytes = Vec::with_capacity(size as usize);
    bytes.extend_from_slice(b"BM");
    bytes.extend_from_slice(&size.to_le_bytes());
    bytes.extend_from_slice(&[0, 0, 0, 0]);
    bytes.extend_from_slice(&54u32.to_le_bytes());
    bytes.extend_from_slice(&40u32.to_le_bytes());
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&24u16.to_le_bytes());
    bytes.extend_from_slice(&[0; 24]);
    for y in 0..height {
        for x in 0..width {
            let v = if (x / 4 + y / 4) % 2 == 0 { 230 } else { 20 };
            bytes.extend_from_slice(&[v, v, v]);
        }
        bytes.resize(bytes.len() + (row - width * 3) as usize, 0);
    }
    std::fs::write(path, bytes)
}

#[test]
fn a_preview_is_a_jpeg_no_larger_than_asked_and_the_original_is_untouched() -> TestResult {
    let dir = tempfile::Builder::new()
        .prefix("organizer-media-")
        .tempdir()?;
    let photo = dir.path().join("damier.bmp");
    write_bmp(&photo, 64, 48)?;
    let before = std::fs::read(&photo)?;

    let jpeg = organizer_media::preview_jpeg(&photo, 32, 0.8)?;
    assert!(
        jpeg.starts_with(&[0xFF, 0xD8, 0xFF]),
        "un JPEG commence par FF D8 FF"
    );
    let copy = dir.path().join("apercu.jpg");
    std::fs::write(&copy, &jpeg)?;
    let info = organizer_media::photo_info(&copy)?;
    assert_eq!((info.width, info.height), (Some(32), Some(24)));

    assert_eq!(
        std::fs::read(&photo)?,
        before,
        "l'original n'est jamais modifié"
    );
    Ok(())
}

#[test]
fn the_size_of_the_photo_is_read() -> TestResult {
    let dir = tempfile::Builder::new()
        .prefix("organizer-media-")
        .tempdir()?;
    let photo = dir.path().join("damier.bmp");
    write_bmp(&photo, 64, 48)?;
    let info = organizer_media::photo_info(&photo)?;
    assert_eq!((info.width, info.height), (Some(64), Some(48)));
    assert_eq!(info.taken, None);
    Ok(())
}

#[test]
fn a_file_that_is_not_an_image_is_refused_cleanly() -> TestResult {
    let dir = tempfile::Builder::new()
        .prefix("organizer-media-")
        .tempdir()?;
    let fake = dir.path().join("faux.arw");
    std::fs::write(&fake, b"pas une image")?;
    assert!(organizer_media::preview_jpeg(&fake, 64, 0.8).is_err());
    assert!(organizer_media::preview_jpeg(&dir.path().join("absent.arw"), 64, 0.8).is_err());
    Ok(())
}

/// Essai sur un vrai RAW : `ORGANIZER_RAW_SAMPLE=/chemin/DSC0001.ARW cargo test -- --ignored`.
#[test]
#[ignore = "demande un vrai fichier RAW, désigné par ORGANIZER_RAW_SAMPLE"]
fn a_real_raw_gives_its_embedded_preview_quickly() -> TestResult {
    let Ok(sample) = std::env::var("ORGANIZER_RAW_SAMPLE") else {
        return Ok(());
    };
    let start = std::time::Instant::now();
    let jpeg = organizer_media::preview_jpeg(Path::new(&sample), 1024, 0.8)?;
    let info = organizer_media::photo_info(Path::new(&sample))?;
    println!("{} octets en {:?} ; {info:?}", jpeg.len(), start.elapsed());
    Ok(())
}

#[test]
fn an_image_without_a_face_has_no_face() -> TestResult {
    let dir = tempfile::Builder::new()
        .prefix("organizer-media-")
        .tempdir()?;
    let photo = dir.path().join("damier.bmp");
    write_bmp(&photo, 256, 192)?;
    let jpeg = organizer_media::preview_jpeg(&photo, 256, 0.9)?;
    assert!(organizer_media::faces(&jpeg)?.is_empty());
    Ok(())
}

/// Essai sur une vraie vidéo : `ORGANIZER_VIDEO_SAMPLE=/chemin/C0001.MP4 cargo test -- --ignored`.
#[test]
#[ignore = "demande une vraie vidéo, désignée par ORGANIZER_VIDEO_SAMPLE"]
fn a_real_video_gives_its_details_and_frames() -> TestResult {
    let Ok(sample) = std::env::var("ORGANIZER_VIDEO_SAMPLE") else {
        return Ok(());
    };
    let start = std::time::Instant::now();
    let info = organizer_media::video_info(Path::new(&sample))?;
    let frames = organizer_media::video_frames(Path::new(&sample), 4, 320.0)?;
    assert_eq!(frames.len(), 4);
    assert!(frames.iter().all(|f| f.starts_with(&[0xFF, 0xD8])));
    println!("{info:?} ; 4 images en {:?}", start.elapsed());
    Ok(())
}

#[test]
fn a_file_that_is_not_a_video_is_refused_cleanly() -> TestResult {
    let dir = tempfile::Builder::new()
        .prefix("organizer-media-")
        .tempdir()?;
    let fake = dir.path().join("faux.mp4");
    std::fs::write(&fake, b"pas une video")?;
    assert!(organizer_media::video_frames(&fake, 4, 320.0).is_err());
    Ok(())
}
