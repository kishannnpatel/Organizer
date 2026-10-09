//! features/mcp.feature : un client MCP obtient un plan, ne peut rien exécuter, et ne
//! reçoit jamais de document sensible.

use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn an_mcp_client_gets_a_plan_but_cannot_execute_it() -> TestResult {
    let home = tempfile::Builder::new()
        .prefix("organizer-test-")
        .tempdir()?;
    let root = home.path().canonicalize()?.join("Téléchargements");
    fs::create_dir_all(&root)?;
    fs::write(root.join("facture-octobre.pdf"), "pdf")?;
    fs::write(
        root.join("rib.txt"),
        "IBAN FR76 3000 6000 0112 3456 7890 189",
    )?;
    // Chemin échappé en JSON : sous Windows, il contient des « \\ ».
    let folder = root.to_string_lossy();
    let call = |id: u32, tool: &str| {
        serde_json::json!({
            "jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": { "name": tool, "arguments": { "folder": folder } }
        })
        .to_string()
    };
    let requests = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#.to_owned(),
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#.to_owned(),
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#.to_owned(),
        call(3, "plan_folder"),
        call(4, "apply_plan"),
    ];

    let mut child = Command::new(env!("CARGO_BIN_EXE_organizer"))
        .arg("mcp")
        .env("HOME", home.path())
        // Sous Windows, le dossier temporaire est dans %LOCALAPPDATA% (zone interdite).
        .env("APPDATA", home.path().join("AppData").join("Roaming"))
        .env("LOCALAPPDATA", home.path().join("AppData").join("Local"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or("stdin")?
        .write_all((requests.join("\n") + "\n").as_bytes())?;
    let output = child.wait_with_output()?;
    let lines: Vec<serde_json::Value> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;

    assert_eq!(lines.len(), 4, "une réponse par requête avec id");
    let tools: Vec<&str> = lines[1]["result"]["tools"]
        .as_array()
        .ok_or("tools")?
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(
        tools
            .iter()
            .all(|t| !t.contains("apply") && !t.contains("exec"))
    );
    // Chemins affichés avec « \\ » sous Windows ; le texte du plan est lui-même du JSON, où
    // ce séparateur est doublé.
    let plan = lines[2]["result"]["content"][0]["text"]
        .as_str()
        .ok_or("plan")?
        .replace("\\\\", "/")
        .replace('\\', "/");
    assert!(plan.contains("Factures/facture-octobre.pdf"));
    assert!(
        !plan.contains("rib.txt"),
        "document sensible jamais envoyé : {plan}"
    );
    assert_eq!(lines[3]["result"]["isError"], true);
    // Et rien n'a bougé.
    assert!(root.join("facture-octobre.pdf").exists());
    Ok(())
}
