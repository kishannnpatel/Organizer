//! Transport HTTPS vers l'API Messages d'Anthropic, avec la clé de l'utilisateur.
//!
//! La boucle d'outils et le choix de ce qui est envoyé vivent dans le cœur
//! (`organizer_core::assistant`) ; ici, seulement l'appel réseau et ses erreurs lisibles.

use std::time::Duration;

use organizer_core::assistant::Llm;
use serde_json::Value;

/// Adresse de l'API (remplaçable pour les tests).
pub const ANTHROPIC_URL: &str = "https://api.anthropic.com";

/// Client de l'API Messages.
pub struct ClaudeHttp {
    key: String,
    base_url: String,
    agent: ureq::Agent,
}

impl ClaudeHttp {
    /// Client vers l'API officielle avec la clé fournie par l'utilisateur.
    pub fn new(key: &str) -> Self {
        Self::with_base_url(key, ANTHROPIC_URL)
    }

    /// Client vers une autre adresse (serveur de test local).
    pub fn with_base_url(key: &str, base_url: &str) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(90)))
            .http_status_as_error(false)
            .build()
            .into();
        Self {
            key: key.trim().to_owned(),
            base_url: base_url.trim_end_matches('/').to_owned(),
            agent,
        }
    }
}

/// Message d'erreur lisible pour un statut HTTP de l'API.
fn explain(status: u16, body: &str) -> String {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(str::to_owned))
        .unwrap_or_default();
    let what = match status {
        401 => "clé d'API refusée : vérifie-la dans les réglages de l'assistant",
        403 => "cette clé n'a pas accès à ce modèle",
        404 => "modèle inconnu",
        429 => "trop de demandes ou crédit épuisé ; réessaie dans un instant",
        500..=599 => "le service de Claude est indisponible pour le moment",
        _ => "requête refusée",
    };
    if detail.is_empty() {
        format!("Claude : {what} (HTTP {status}).")
    } else {
        format!("Claude : {what} (HTTP {status} : {detail}).")
    }
}

impl Llm for ClaudeHttp {
    fn messages(&self, body: &Value) -> Result<Value, String> {
        if self.key.is_empty() {
            return Err("Aucune clé d'API Claude n'est enregistrée.".into());
        }
        let mut response = self
            .agent
            .post(&format!("{}/v1/messages", self.base_url))
            .header("x-api-key", &self.key)
            .header("anthropic-version", "2023-06-01")
            .header("content-type", "application/json")
            .send(body.to_string().as_bytes())
            .map_err(|e| format!("Claude injoignable : {e}"))?;
        let status = response.status().as_u16();
        let text = response
            .body_mut()
            .read_to_string()
            .map_err(|e| format!("réponse de Claude illisible : {e}"))?;
        if status != 200 {
            return Err(explain(status, &text));
        }
        serde_json::from_str(&text).map_err(|e| format!("réponse de Claude illisible : {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    /// Faux serveur HTTP local : une seule requête, une réponse écrite d'avance.
    fn serve_once(
        status: &str,
        body: &'static str,
    ) -> std::io::Result<(String, std::thread::JoinHandle<String>)> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let url = format!("http://{}", listener.local_addr()?);
        let status = status.to_owned();
        let handle = std::thread::spawn(move || {
            let Ok((stream, _)) = listener.accept() else {
                return String::new();
            };
            let mut reader = BufReader::new(stream);
            let mut head = String::new();
            let mut length = 0;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap_or(0);
                }
                head.push_str(&line);
            }
            let mut request = vec![0; length];
            let _ = reader.read_exact(&mut request);
            let reply = format!(
                "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = reader.get_mut().write_all(reply.as_bytes());
            head + &String::from_utf8_lossy(&request)
        });
        Ok((url, handle))
    }

    #[test]
    fn the_key_and_version_headers_are_sent_and_the_json_comes_back()
    -> Result<(), Box<dyn std::error::Error>> {
        let (url, server) = serve_once(
            "200 OK",
            r#"{"content":[{"type":"text","text":"ok"}],"stop_reason":"end_turn"}"#,
        )?;
        let reply = ClaudeHttp::with_base_url("cle-de-test", &url)
            .messages(&serde_json::json!({"model": "m"}))?;
        assert_eq!(reply["content"][0]["text"], "ok");
        let request = server.join().map_err(|_| "serveur")?.to_lowercase();
        assert!(request.starts_with("post /v1/messages"));
        assert!(request.contains("x-api-key: cle-de-test"));
        assert!(request.contains("anthropic-version: 2023-06-01"));
        assert!(request.contains(r#"{"model":"m"}"#));
        Ok(())
    }

    #[test]
    fn a_refused_key_gives_a_clear_message() -> Result<(), Box<dyn std::error::Error>> {
        let (url, server) = serve_once(
            "401 Unauthorized",
            r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#,
        )?;
        let error = ClaudeHttp::with_base_url("mauvaise", &url).messages(&serde_json::json!({}));
        let _ = server.join();
        assert_eq!(
            error,
            Err("Claude : clé d'API refusée : vérifie-la dans les réglages de l'assistant (HTTP 401 : invalid x-api-key).".into())
        );
        assert!(
            ClaudeHttp::new("  ")
                .messages(&serde_json::json!({}))
                .is_err_and(|e| e.contains("Aucune clé"))
        );
        Ok(())
    }
}
