//! Envoyer sans traces, la part du système : les propriétés d'un PDF lues et retirées par
//! PDFKit (script JavaScript for Automation), et les photos HEIC converties en JPEG par `sips`
//! (le nettoyage lui-même est dans `organizer_core::traces`). Les originaux ne sont que lus.
//! Ailleurs que sur macOS : refusé.

use std::path::Path;
use std::time::Duration;

const SCRIPT: &str = include_str!("pdfmeta.js");

/// Propriétés du PDF (`Author`, `Creator`, `Producer`, `Title`…), telles que PDFKit les lit.
pub fn pdf_properties(path: &Path) -> Result<Vec<(String, String)>, String> {
    if !cfg!(target_os = "macos") {
        return Err("disponible sur macOS seulement".into());
    }
    let out = crate::command::run_within(
        "/usr/bin/osascript",
        &[
            "-l",
            "JavaScript",
            "-e",
            SCRIPT,
            "lire",
            &path.to_string_lossy(),
        ],
        Duration::from_secs(30),
    )
    .ok_or("PDF illisible ou protégé par un mot de passe")?;
    Ok(out
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .filter(|(_, v)| !v.is_empty())
        .collect())
}

/// Le PDF réécrit par PDFKit sans aucune propriété, puis sans métadonnées XMP.
pub fn pdf_clean(path: &Path) -> Result<Vec<u8>, String> {
    if !cfg!(target_os = "macos") {
        return Err("disponible sur macOS seulement".into());
    }
    let work = tempfile::Builder::new()
        .prefix("organizer-traces-")
        .tempdir()
        .map_err(|e| e.to_string())?;
    let output = work.path().join("propre.pdf");
    crate::command::run_within(
        "/usr/bin/osascript",
        &[
            "-l",
            "JavaScript",
            "-e",
            SCRIPT,
            "nettoyer",
            &path.to_string_lossy(),
            &output.to_string_lossy(),
        ],
        Duration::from_secs(60),
    )
    .ok_or("PDF illisible ou protégé par un mot de passe")?;
    let bytes = std::fs::read(&output).map_err(|e| e.to_string())?;
    Ok(organizer_core::traces::pdf_strip_xmp(&bytes))
}

/// La photo HEIC convertie en JPEG par le système (métadonnées comprises : elles sont
/// ensuite retirées par le nettoyage JPEG).
pub fn heic_to_jpeg(path: &Path) -> Result<Vec<u8>, String> {
    if !cfg!(target_os = "macos") {
        return Err("disponible sur macOS seulement".into());
    }
    let work = tempfile::Builder::new()
        .prefix("organizer-traces-")
        .tempdir()
        .map_err(|e| e.to_string())?;
    let output = work.path().join("photo.jpg");
    crate::command::run_within(
        "/usr/bin/sips",
        &[
            "-s",
            "format",
            "jpeg",
            "-s",
            "formatOptions",
            "best",
            &path.to_string_lossy(),
            "--out",
            &output.to_string_lossy(),
        ],
        Duration::from_secs(30),
    )
    .ok_or("photo illisible")?;
    std::fs::read(&output).map_err(|e| e.to_string())
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn a_pdf_loses_its_author_but_keeps_its_pages() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let text = dir.path().join("cv.txt");
        std::fs::write(&text, "Curriculum vitae\n")?;
        let printed = Command::new("/usr/sbin/cupsfilter")
            .arg("-t")
            .arg("CV Kishan Patel")
            .arg(&text)
            .output()?;
        if !printed.status.success() || printed.stdout.is_empty() {
            return Ok(()); // Impression indisponible sur cette machine : rien à vérifier.
        }
        let pdf = dir.path().join("cv.pdf");
        std::fs::write(&pdf, &printed.stdout)?;
        let before = pdf_properties(&pdf)?;
        assert!(!before.is_empty(), "{before:?}");

        let clean = pdf_clean(&pdf)?;
        assert!(clean.starts_with(b"%PDF"));
        let copy = dir.path().join("propre.pdf");
        std::fs::write(&copy, &clean)?;
        assert_eq!(pdf_properties(&copy)?, Vec::<(String, String)>::new());
        assert_eq!(std::fs::read(&pdf)?, printed.stdout, "original intact");
        assert!(pdf_clean(&text).is_err());
        Ok(())
    }

    /// Une vraie photo (rendue par `sips`), avec un bloc EXIF « Apple » ajouté : la copie
    /// nettoyée n'a plus de traces et s'ouvre toujours, à la même taille.
    #[test]
    fn a_cleaned_photo_still_opens() -> Result<(), Box<dyn std::error::Error>> {
        use organizer_core::traces::{jpeg_clean, jpeg_traces};
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let text = dir.path().join("photo.txt");
        std::fs::write(&text, "Vacances\n")?;
        let printed = Command::new("/usr/sbin/cupsfilter").arg(&text).output()?;
        if !printed.status.success() || printed.stdout.is_empty() {
            return Ok(());
        }
        std::fs::write(dir.path().join("photo.pdf"), &printed.stdout)?;
        let jpeg = dir.path().join("photo.jpg");
        Command::new("/usr/bin/sips")
            .args(["-s", "format", "jpeg"])
            .arg(dir.path().join("photo.pdf"))
            .arg("--out")
            .arg(&jpeg)
            .output()?;
        let original = std::fs::read(&jpeg)?;
        let exif =
            b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x0f\0\x02\0\0\0\x06\0\0\0\x1a\0\0\0\0Apple\0";
        let mut tagged = original[..2].to_vec();
        tagged.extend_from_slice(&[0xFF, 0xE1, 0, u8::try_from(exif.len() + 2)?]);
        tagged.extend_from_slice(exif);
        tagged.extend_from_slice(&original[2..]);
        assert!(
            jpeg_traces(&tagged).is_some_and(|t| t.contains(&"appareil : Apple".to_owned())),
            "{:?}",
            jpeg_traces(&tagged)
        );

        let clean = jpeg_clean(&tagged).ok_or("nettoyage")?;
        assert_eq!(jpeg_traces(&clean), Some(Vec::new()));
        let copy = dir.path().join("propre.jpg");
        std::fs::write(&copy, &clean)?;
        let size = |path: &Path| -> Result<String, Box<dyn std::error::Error>> {
            let out = Command::new("/usr/bin/sips")
                .args(["-g", "pixelWidth", "-g", "pixelHeight"])
                .arg(path)
                .output()?;
            Ok(String::from_utf8_lossy(&out.stdout)
                .lines()
                .skip(1)
                .collect::<Vec<_>>()
                .join(" "))
        };
        assert!(size(&copy)?.contains("pixelWidth"), "{}", size(&copy)?);
        assert_eq!(size(&copy)?, size(&jpeg)?);
        Ok(())
    }
}
