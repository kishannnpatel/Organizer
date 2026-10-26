//! Filigrane sur un document (PDF ou image), dessiné par les frameworks du Mac (PDFKit,
//! AppKit) depuis un petit script JavaScript for Automation lancé par `osascript` : le texte
//! est incrusté dans l'image de chaque page, puis les pages sont assemblées en PDF par
//! `organizer_core::pdf`. Le document d'origine n'est que lu. Ailleurs que sur macOS : refusé.

use std::path::Path;

use organizer_core::pdf::{JpegPage, from_jpegs};

const SCRIPT: &str = include_str!("stamp.js");
/// Longueur maximale du texte du filigrane.
pub const MAX_TEXT: usize = 120;

/// Le PDF filigrané de `input`, toutes ses pages comprises.
pub fn watermark(input: &Path, text: &str) -> Result<Vec<u8>, String> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > MAX_TEXT {
        return Err(format!(
            "texte du filigrane vide ou trop long ({MAX_TEXT} caractères au plus)"
        ));
    }
    if !cfg!(target_os = "macos") {
        return Err("le filigrane n'existe que sur macOS".into());
    }
    let work = tempfile::Builder::new()
        .prefix("organizer-filigrane-")
        .tempdir()
        .map_err(|e| e.to_string())?;
    let sizes = crate::command::run_within(
        "/usr/bin/osascript",
        &[
            "-l",
            "JavaScript",
            "-e",
            SCRIPT,
            &input.to_string_lossy(),
            &work.path().to_string_lossy(),
            text,
        ],
        std::time::Duration::from_secs(60),
    )
    .ok_or("document illisible ou format non pris en charge")?;
    let mut pages = Vec::new();
    for (i, line) in sizes.lines().filter(|l| !l.trim().is_empty()).enumerate() {
        let numbers: Vec<f64> = line
            .split_whitespace()
            .filter_map(|n| n.parse().ok())
            .collect();
        let [width, height, w, h] = numbers[..] else {
            return Err("réponse inattendue du rendu".into());
        };
        let data = std::fs::read(work.path().join(format!("page-{i}.jpg")))
            .map_err(|e| format!("page {} : {e}", i + 1))?;
        pages.push(JpegPage {
            data,
            width: width as u32,
            height: height as u32,
            points: (w, h),
        });
    }
    if pages.is_empty() {
        return Err("aucune page".into());
    }
    Ok(from_jpegs(&pages))
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::process::Command;

    /// Un PDF de deux pages (texte imprimé par `cupsfilter`) : deux pages filigranées, sans
    /// plus aucun texte sélectionnable, et l'original intact.
    #[test]
    fn every_page_is_watermarked_and_the_original_is_untouched()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let text = dir.path().join("cni.txt");
        std::fs::write(&text, "RECTO\n\x0cVERSO\n")?;
        let pdf = Command::new("/usr/sbin/cupsfilter").arg(&text).output()?;
        if !pdf.status.success() || pdf.stdout.is_empty() {
            return Ok(()); // Impression indisponible sur cette machine : rien à vérifier.
        }
        let original = dir.path().join("cni.pdf");
        std::fs::write(&original, &pdf.stdout)?;

        let stamped = watermark(&original, "Dossier de location - 26/10/2026")?;
        let shown = String::from_utf8_lossy(&stamped);
        assert!(stamped.starts_with(b"%PDF-1.4"));
        assert!(shown.contains("/Count 2"), "deux pages");
        assert_eq!(shown.matches("/Filter /DCTDecode").count(), 2);
        assert!(
            !shown.contains("/Font"),
            "aucun texte qu'on pourrait retirer"
        );
        assert_eq!(std::fs::read(&original)?, pdf.stdout);

        assert!(
            watermark(&text, "x").is_err(),
            "un texte n'est pas un document"
        );
        assert!(watermark(&original, "  ").is_err());
        Ok(())
    }
}
