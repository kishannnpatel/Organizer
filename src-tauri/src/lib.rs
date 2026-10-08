//! Coquille Tauri : chaque commande est une façade fine sur `organizer-core`.

use serde::Serialize;

/// Identité du cœur telle que l'interface la reçoit.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct AppInfo {
    pub core_name: String,
    pub core_version: String,
}

/// Renvoie l'identité du cœur compilé dans l'application.
#[tauri::command]
fn app_info() -> AppInfo {
    let info = organizer_core::build_info();
    AppInfo {
        core_name: info.name.to_owned(),
        core_version: info.version.to_owned(),
    }
}

/// Démarre l'application.
pub fn run() {
    let result = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![app_info])
        .run(tauri::generate_context!());
    if let Err(error) = result {
        eprintln!("organizer : l'application n'a pas pu démarrer : {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Contrat avec l'interface : ui/src/lib/api.ts lit exactement ces deux champs.
    #[test]
    fn app_info_serializes_the_fields_the_ui_reads() -> Result<(), serde_json::Error> {
        let json = serde_json::to_value(app_info())?;
        assert_eq!(json["core_name"], "organizer-core");
        assert!(json["core_version"].is_string());
        assert_eq!(json.as_object().map(|o| o.len()), Some(2));
        Ok(())
    }
}
