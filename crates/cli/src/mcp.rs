//! Serveur MCP (SPEC §3.21) : l'organisateur devient un « bras » pour d'autres agents.
//! Transport stdio, JSON-RPC 2.0, un message par ligne. Outils en **lecture seule** :
//! l'exécution d'un plan n'existe pas ici, l'humain valide dans l'application. Les
//! documents détectés comme sensibles ne sont jamais renvoyés au client.

use std::collections::HashSet;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use organizer_core::analysis;
use organizer_core::forbidden::ForbiddenRules;
use organizer_core::plan::{Scheme, propose};
use organizer_core::scan::{Depth, scan};
use serde_json::{Value, json};

/// Boucle du serveur : lit les requêtes sur `input`, répond sur `output`.
pub fn serve(
    input: impl BufRead,
    mut output: impl Write,
    rules: &ForbiddenRules,
) -> io::Result<()> {
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<Value>(&line) {
            Ok(request) => handle(&request, rules),
            Err(error) => Some(failure(
                Value::Null,
                -32700,
                &format!("JSON invalide : {error}"),
            )),
        };
        if let Some(response) = response {
            writeln!(output, "{response}")?;
            output.flush()?;
        }
    }
    Ok(())
}

fn handle(request: &Value, rules: &ForbiddenRules) -> Option<Value> {
    let id = request.get("id").cloned();
    let method = request["method"].as_str().unwrap_or_default();
    // Une notification (sans id) n'appelle pas de réponse.
    let id = id?;
    let result = match method {
        "initialize" => json!({
            "protocolVersion": request["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "organizer", "version": env!("CARGO_PKG_VERSION") },
            "instructions": "Outils en lecture seule. Aucun outil n'exécute de rangement : propose un plan, l'utilisateur le valide dans l'application Organizer."
        }),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => call(&request["params"], rules),
        _ => return Some(failure(id, -32601, &format!("méthode inconnue : {method}"))),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn failure(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn folder_schema(extra: Value) -> Value {
    let mut properties =
        json!({ "folder": { "type": "string", "description": "Chemin absolu du dossier" } });
    if let (Some(base), Some(more)) = (properties.as_object_mut(), extra.as_object()) {
        base.extend(more.clone());
    }
    let required: Vec<&String> = properties
        .as_object()
        .map(|o| o.keys().collect())
        .unwrap_or_default();
    json!({ "type": "object", "properties": properties, "required": required })
}

fn tools() -> Value {
    json!([
        { "name": "plan_folder", "description": "Calcule un plan de rangement (aperçu). Ne déplace rien.", "inputSchema": folder_schema(json!({})) },
        { "name": "search_files", "description": "Recherche locale par mots dans un dossier.", "inputSchema": folder_schema(json!({ "query": { "type": "string" } })) },
        { "name": "forgotten_folders", "description": "Sous-dossiers dont rien n'a servi depuis N ans.", "inputSchema": folder_schema(json!({ "years": { "type": "integer", "minimum": 1, "maximum": 20 } })) },
        { "name": "disk_usage", "description": "Espace occupé, mesuré.", "inputSchema": folder_schema(json!({})) }
    ])
}

fn call(params: &Value, rules: &ForbiddenRules) -> Value {
    let name = params["name"].as_str().unwrap_or_default();
    let args = &params["arguments"];
    match run_tool(name, args, rules) {
        Ok(text) => json!({ "content": [{ "type": "text", "text": text }] }),
        Err(message) => {
            json!({ "content": [{ "type": "text", "text": message }], "isError": true })
        }
    }
}

fn run_tool(name: &str, args: &Value, rules: &ForbiddenRules) -> Result<String, String> {
    let folder = args["folder"]
        .as_str()
        .ok_or("argument « folder » manquant")?;
    let root = Path::new(folder)
        .canonicalize()
        .map_err(|e| format!("dossier introuvable : {e}"))?;
    // Jamais de document sensible vers un client MCP (SPEC §3.19).
    let sensitive: HashSet<PathBuf> = analysis::sensitive_files(&root, rules)
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|f| f.path)
        .collect();
    let rel = |p: &Path| {
        p.strip_prefix(&root)
            .unwrap_or(p)
            .to_string_lossy()
            .into_owned()
    };
    match name {
        "plan_folder" => {
            let plan = propose(
                &scan(&root, rules, Depth::TopLevel).map_err(|e| e.to_string())?,
                Scheme::ByType,
                rules,
            );
            let moves: Vec<Value> = plan
                .moves
                .iter()
                .filter(|m| !sensitive.contains(&m.from))
                .map(|m| json!({ "from": rel(&m.from), "to": rel(&m.to) }))
                .collect();
            Ok(json!({ "moves": moves, "note": "Aperçu seulement : l'utilisateur doit valider dans l'application." }).to_string())
        }
        "search_files" => {
            let query = args["query"]
                .as_str()
                .ok_or("argument « query » manquant")?;
            let hits: Vec<String> = analysis::search(&root, rules, query)
                .map_err(|e| e.to_string())?
                .into_iter()
                .filter(|(p, _)| !sensitive.contains(p))
                .map(|(p, _)| rel(&p))
                .collect();
            Ok(json!(hits).to_string())
        }
        "forgotten_folders" => {
            let years = args["years"].as_u64().unwrap_or(2).clamp(1, 20);
            let found = analysis::forgotten_folders(
                &root,
                rules,
                Duration::from_secs(years * 365 * 86_400),
                SystemTime::now(),
            )
            .map_err(|e| e.to_string())?;
            Ok(json!(
                found
                    .iter()
                    .map(|f| json!({ "folder": rel(&f.path), "files": f.files, "bytes": f.bytes }))
                    .collect::<Vec<_>>()
            )
            .to_string())
        }
        "disk_usage" => {
            let usage = analysis::disk_usage(&root, rules).map_err(|e| e.to_string())?;
            Ok(json!({ "total_bytes": usage.total, "by_type": usage.by_type }).to_string())
        }
        other => Err(format!(
            "outil inconnu : {other} (aucun outil MCP n'exécute de rangement)"
        )),
    }
}
