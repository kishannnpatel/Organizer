//! « La CLI respecte les politiques » (features/politiques.feature) : un plan JSON modifié
//! à la main pour sortir un fichier d'un dépôt git est refusé, le reste est appliqué.

use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn a_hand_edited_plan_cannot_touch_a_git_repository() -> TestResult {
    let home = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let root = home.path().canonicalize()?.join("bureau");
    fs::create_dir_all(root.join("mon-site/.git"))?;
    fs::write(root.join("mon-site/index.html"), "<html>")?;
    fs::write(root.join("notes.txt"), "notes")?;
    let plan = root.with_file_name("plan.json");
    fs::write(
        &plan,
        r#"[{"from":"notes.txt","to":"Documents/notes.txt"},{"from":"mon-site/index.html","to":"Autres/index.html"}]"#,
    )?;

    let mut child = Command::new(env!("CARGO_BIN_EXE_organizer"))
        .args(["apply", "--plan"])
        .arg(&plan)
        .arg(&root)
        .env("HOME", home.path())
        .env("XDG_DATA_HOME", home.path().join("data"))
        // Sous Windows, le dossier temporaire est dans %LOCALAPPDATA%, zone interdite : les
        // données d'applications du test sont donc placées ailleurs, dans son propre dossier.
        .env("APPDATA", home.path().join("AppData").join("Roaming"))
        .env("LOCALAPPDATA", home.path().join("AppData").join("Local"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    child.stdin.take().ok_or("stdin")?.write_all(b"o\n")?;
    let output = child.wait_with_output()?;
    // Chemins affichés avec « \\ » sous Windows.
    let stdout = String::from_utf8_lossy(&output.stdout).replace('\\', "/");

    assert!(output.status.success(), "{stdout}");
    assert!(
        stdout.contains("refusé : mon-site/index.html - dépôt git"),
        "{stdout}"
    );
    assert!(root.join("mon-site/index.html").exists());
    assert!(root.join("Documents/notes.txt").exists());
    Ok(())
}

#[test]
fn nothing_moves_when_the_user_says_no() -> TestResult {
    let home = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let root = home.path().canonicalize()?.join("bureau");
    fs::create_dir_all(&root)?;
    fs::write(root.join("a.pdf"), "a")?;

    let mut child = Command::new(env!("CARGO_BIN_EXE_organizer"))
        .arg("apply")
        .arg(&root)
        .env("HOME", home.path())
        .env("XDG_DATA_HOME", home.path().join("data"))
        // Sous Windows, le dossier temporaire est dans %LOCALAPPDATA%, zone interdite : les
        // données d'applications du test sont donc placées ailleurs, dans son propre dossier.
        .env("APPDATA", home.path().join("AppData").join("Roaming"))
        .env("LOCALAPPDATA", home.path().join("AppData").join("Local"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    child.stdin.take().ok_or("stdin")?.write_all(b"\n")?;
    let output = child.wait_with_output()?;

    assert!(String::from_utf8_lossy(&output.stdout).contains("Rien n'a bougé"));
    assert!(root.join("a.pdf").exists());
    Ok(())
}

#[test]
fn bad_usage_explains_itself() -> TestResult {
    let output = Command::new(env!("CARGO_BIN_EXE_organizer"))
        .arg("nimportequoi")
        .output()?;
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("Usage"));
    Ok(())
}
