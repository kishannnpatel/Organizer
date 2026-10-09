//! Vraie corbeille du système. Aucun test ne touche la corbeille de l'utilisateur :
//! - Linux : `scripts/check.sh` fait pointer `XDG_DATA_HOME` vers un dossier temporaire, et
//!   le test refuse de tourner sinon ;
//! - macOS : test `#[ignore]`, lancé seulement en CI (machine jetable) ;
//! - Windows : corbeille désactivée pour l'instant, le test vérifie le refus.

use std::fs;

use organizer_core::trash::Trash;
use organizer_os::NativeTrash;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn round_trip() -> TestResult {
    let dir = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let root = dir.path().canonicalize()?;
    let file = root.join("à jeter.txt");
    fs::write(&file, "contenu")?;
    let identity = organizer_core::identity::FileIdentity::of(&fs::symlink_metadata(&file)?);
    let trash = NativeTrash;

    let mut item = trash.trash(&file)?;
    assert!(!file.exists(), "parti à la corbeille");
    // L'exécuteur renseigne l'identité de ce qu'il a jeté ; on fait de même ici.
    item.identity = Some(identity);

    // Rien n'est écrasé si la place a été reprise entre-temps.
    fs::write(&file, "nouveau")?;
    assert!(trash.restore(&item).is_err());
    assert_eq!(fs::read_to_string(&file)?, "nouveau");
    fs::rename(&file, root.join("mis de côté.txt"))?;

    trash.restore(&item)?;
    assert_eq!(fs::read_to_string(&file)?, "contenu");
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn freedesktop_trash_round_trip_in_a_temporary_xdg_data_home() -> TestResult {
    let data_home = std::env::var("XDG_DATA_HOME")
        .map_err(|_| "XDG_DATA_HOME absent : lancer via `npm run check`")?;
    let temp = std::env::temp_dir().canonicalize()?;
    if !std::path::Path::new(&data_home)
        .canonicalize()?
        .starts_with(&temp)
    {
        return Err("XDG_DATA_HOME doit être un dossier temporaire".into());
    }
    round_trip()
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "touche la corbeille de la session : CI uniquement"]
fn native_trash_round_trip() -> TestResult {
    round_trip()
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
#[test]
fn unsupported_systems_refuse_instead_of_deleting() -> TestResult {
    let dir = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let file = dir.path().join("a.txt");
    fs::write(&file, "a")?;
    assert!(NativeTrash.trash(&file).is_err());
    assert!(file.exists());
    Ok(())
}
