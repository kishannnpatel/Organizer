//! Fonctions du système qui demandent des appels natifs, isolées ici pour que le reste du
//! dépôt garde `unsafe_code = forbid`. Sur macOS : état iCloud d'un élément. Ailleurs, ces
//! fonctions répondent « inconnu » ou « indisponible ».

#[cfg(target_os = "macos")]
mod icloud;

use std::path::Path;

/// L'élément est-il dans iCloud Drive (ou dans un dossier synchronisé par iCloud, comme
/// Bureau et Documents) ? `None` si le système ne le dit pas.
pub fn in_icloud(path: &Path) -> Option<bool> {
    #[cfg(target_os = "macos")]
    {
        icloud::is_ubiquitous(path)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_temporary_file_is_not_in_icloud() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "a")?;
        assert_ne!(in_icloud(&file), Some(true));
        Ok(())
    }
}
