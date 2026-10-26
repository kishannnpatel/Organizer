//! Lire le texte d'une image ou d'un PDF scanné, sur ce Mac : le framework Vision d'Apple
//! (reconnaissance de texte « précise », français et anglais). Rien ne part sur le réseau.
//! Ailleurs que sur macOS : aucun texte.

use std::path::Path;

/// Taille maximale d'un fichier lu (un scan de pièce d'identité fait quelques Mo).
const MAX_BYTES: u64 = 40 * 1024 * 1024;

/// Lignes de texte reconnues dans `path` (image ou première page d'un PDF). `None` si le
/// fichier ne se lit pas ou si Vision n'y trouve rien.
///
/// Le fichier est d'abord converti par `sips` en JPEG, dans un dossier temporaire privé : fond
/// blanc (une image transparente se lirait noir sur noir), PDF rendu assez grand pour les
/// petits caractères. Deux lectures, à deux tailles : la reconnaissance se trompe parfois à
/// une taille et pas à l'autre ; les lignes des deux sont rendues, à la suite. L'original n'est
/// jamais modifié.
pub fn recognize(path: &Path) -> Option<Vec<String>> {
    if std::fs::metadata(path).ok()?.len() > MAX_BYTES {
        return None;
    }
    let prepared = tempfile::Builder::new()
        .prefix("organizer-ocr-")
        .tempdir()
        .ok()?;
    let mut lines: Vec<String> = Vec::new();
    for size in ["2000", "3000"] {
        // Deux étapes : rendu en PNG à la bonne taille (PDF, HEIC…), puis JPEG sans
        // redimensionner (fond blanc ; redimensionner pendant cette étape brouille le texte).
        let sips = |args: &[&str]| crate::command::run("/usr/bin/sips", args).is_some();
        let rendered = prepared.path().join(format!("page-{size}.png"));
        let page = prepared.path().join(format!("page-{size}.jpg"));
        let (input, png, jpeg) = (
            path.to_string_lossy(),
            rendered.to_string_lossy(),
            page.to_string_lossy(),
        );
        let converted = sips(&["-s", "format", "png", "-Z", size, &input, "--out", &png])
            && rendered.is_file()
            && sips(&["-s", "format", "jpeg", &png, "--out", &jpeg])
            && page.is_file();
        if !converted {
            return read_text(path);
        }
        for line in read_text(&page).unwrap_or_default() {
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
    }
    (!lines.is_empty()).then_some(lines)
}

/// Reconnaissance de texte par Vision sur une image déjà lisible par ImageIO.
fn read_text(path: &Path) -> Option<Vec<String>> {
    #[cfg(target_os = "macos")]
    {
        use objc2::AllocAnyThread;
        use objc2::rc::Retained;
        use objc2_foundation::{NSArray, NSData, NSDictionary, NSString};
        use objc2_vision::{
            VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel,
        };

        let bytes = std::fs::read(path).ok()?;
        let data = NSData::with_bytes(&bytes);
        let handler = VNImageRequestHandler::initWithData_options(
            VNImageRequestHandler::alloc(),
            &data,
            &NSDictionary::new(),
        );
        let request = VNRecognizeTextRequest::new();
        request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
        request.setUsesLanguageCorrection(false);
        request.setRecognitionLanguages(&NSArray::from_retained_slice(&[
            NSString::from_str("fr-FR"),
            NSString::from_str("en-US"),
        ]));
        // VNRecognizeTextRequest → VNImageBasedRequest → VNRequest.
        let as_request: Retained<VNRequest> =
            Retained::into_super(Retained::into_super(request.clone()));
        handler
            .performRequests_error(&NSArray::from_retained_slice(&[as_request]))
            .ok()?;
        let lines: Vec<String> = request
            .results()?
            .iter()
            .filter_map(|observation| {
                observation
                    .topCandidates(1)
                    .firstObject()
                    .map(|text| text.string().to_string())
            })
            .collect();
        (!lines.is_empty()).then_some(lines)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        None
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::process::Command;

    /// Un texte imprimé en PDF (`cupsfilter`) puis converti en image (`sips`) : plus aucune
    /// couche texte, seule la reconnaissance peut le lire.
    #[test]
    fn the_text_of_a_scanned_image_is_read_locally() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let text = dir.path().join("scan.txt");
        std::fs::write(
            &text,
            "PASSEPORT / PASSPORT\nDate d'expiration / Date of expiry : 12 03 2031\n",
        )?;
        let pdf = Command::new("/usr/sbin/cupsfilter").arg(&text).output()?;
        if !pdf.status.success() || pdf.stdout.is_empty() {
            return Ok(()); // Impression indisponible sur cette machine : rien à vérifier.
        }
        std::fs::write(dir.path().join("scan.pdf"), &pdf.stdout)?;
        let png = dir.path().join("scan.png");
        Command::new("/usr/bin/sips")
            .args(["-s", "format", "png", "-Z", "1600"])
            .arg(dir.path().join("scan.pdf"))
            .arg("--out")
            .arg(&png)
            .output()?;

        // Image transparente (noir sur transparent) et PDF sans couche texte.
        for scan in [png, dir.path().join("scan.pdf")] {
            let all = recognize(&scan).ok_or("rien lu")?.join("\n");
            assert!(all.contains("PASSEPORT"), "{all}");
            assert!(all.contains("12 03 2031"), "{all}");
        }
        assert_eq!(
            recognize(&text),
            None,
            "un fichier texte n'est pas une image"
        );
        Ok(())
    }
}
