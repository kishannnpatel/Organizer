//! Mes disques : le catalogue des disques externes (noms, tailles et dates des fichiers,
//! jamais leur contenu), pour savoir ce qu'ils contiennent même débranchés. Lecture seule sur
//! les disques ; le catalogue est gardé dans `disques.json`, dans les données de l'application.

use std::path::{Path, PathBuf};

use organizer_core::disks::{self, Catalog, VolumeInfo};
use serde::{Deserialize, Serialize};

use crate::{AppState, SUGGESTION_BUDGET};

/// Fichiers notés au plus par disque : au-delà, le catalogue est dit partiel.
const MAX_FILES: usize = 200_000;
const FILE: &str = "disques.json";

/// Un disque branché.
#[derive(Debug, Serialize)]
pub struct PluggedDto {
    mount: String,
    name: String,
    uuid: String,
    protocol: String,
    total: Option<u64>,
    /// Date du catalogue de ce disque, s'il en a un.
    catalogued: Option<u64>,
}

/// Un disque catalogué, branché ou non.
#[derive(Debug, Serialize)]
pub struct CatalogDto {
    uuid: String,
    name: String,
    at_unix: u64,
    count: usize,
    bytes: u64,
    complete: bool,
    plugged: bool,
}

#[derive(Debug, Serialize)]
pub struct DisksDto {
    plugged: Vec<PluggedDto>,
    catalogs: Vec<CatalogDto>,
}

/// Un fichier trouvé dans un catalogue.
#[derive(Debug, Serialize)]
pub struct DiskHitDto {
    disk: String,
    uuid: String,
    /// Chemin depuis la racine du disque.
    path: String,
    size: u64,
    modified: u64,
    /// Chemin complet si le disque est branché (pour le montrer dans le Finder).
    full: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Stored {
    catalogs: Vec<Catalog>,
}

/// Catalogues gardés. Fichier absent ou vidé (« Effacer mes données ») : aucun.
fn load(path: &Path) -> Result<Stored, String> {
    match std::fs::read_to_string(path) {
        Ok(text) if text.trim().is_empty() => Ok(Stored::default()),
        Ok(text) => serde_json::from_str(&text)
            .map_err(|e| format!("catalogue des disques illisible : {e}")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Stored::default()),
        Err(error) => Err(error.to_string()),
    }
}

fn save(path: &Path, stored: &Stored) -> Result<(), String> {
    let text = serde_json::to_string(stored).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| format!("{FILE} : {e}"))
}

fn dto(stored: &Stored, plugged: &[(PathBuf, VolumeInfo)]) -> DisksDto {
    let uuid_of = |info: &VolumeInfo| info.uuid.clone().unwrap_or_default();
    let mut catalogs: Vec<CatalogDto> = stored
        .catalogs
        .iter()
        .map(|c| CatalogDto {
            uuid: c.uuid.clone(),
            name: c.name.clone(),
            at_unix: c.at_unix,
            count: c.files.len(),
            bytes: c.files.iter().map(|f| f.size).sum(),
            complete: c.complete,
            plugged: plugged.iter().any(|(_, info)| uuid_of(info) == c.uuid),
        })
        .collect();
    catalogs.sort_by_key(|a| a.name.to_lowercase());
    DisksDto {
        plugged: plugged
            .iter()
            .map(|(mount, info)| PluggedDto {
                mount: mount.to_string_lossy().into_owned(),
                name: info.name.clone(),
                uuid: uuid_of(info),
                protocol: info.protocol.clone(),
                total: info.total,
                catalogued: stored
                    .catalogs
                    .iter()
                    .find(|c| c.uuid == uuid_of(info))
                    .map(|c| c.at_unix),
            })
            .collect(),
        catalogs,
    }
}

/// Disques branchés et disques catalogués.
#[tauri::command(async)]
pub fn disks_status(state: tauri::State<'_, AppState>) -> Result<DisksDto, String> {
    status(&state, &organizer_os::disks::plugged())
}

pub(crate) fn status(
    state: &AppState,
    plugged: &[(PathBuf, VolumeInfo)],
) -> Result<DisksDto, String> {
    Ok(dto(&load(&state.data_dir.join(FILE))?, plugged))
}

/// Disques catalogués pour l'assistant, avec leur point de montage s'ils sont branchés. Aucun
/// catalogue (ou illisible) : rien, sans interroger les disques branchés.
pub(crate) fn known(state: &AppState) -> Vec<disks::KnownDisk> {
    let stored = load(&state.data_dir.join(FILE)).unwrap_or_default();
    if stored.catalogs.is_empty() {
        return Vec::new();
    }
    let plugged = organizer_os::disks::plugged();
    stored
        .catalogs
        .into_iter()
        .map(|catalog| {
            let mount = plugged
                .iter()
                .find(|(_, info)| info.uuid.as_deref() == Some(catalog.uuid.as_str()))
                .map(|(mount, _)| mount.clone());
            disks::KnownDisk { catalog, mount }
        })
        .collect()
}

/// Catalogue (ou met à jour le catalogue de) le disque branché `uuid`.
#[tauri::command(async)]
pub fn disk_catalog(state: tauri::State<'_, AppState>, uuid: String) -> Result<DisksDto, String> {
    catalog(
        &state,
        &organizer_os::disks::plugged(),
        &uuid,
        std::time::SystemTime::now(),
    )
}

pub(crate) fn catalog(
    state: &AppState,
    plugged: &[(PathBuf, VolumeInfo)],
    uuid: &str,
    now: std::time::SystemTime,
) -> Result<DisksDto, String> {
    let (mount, info) = plugged
        .iter()
        .find(|(_, info)| info.uuid.as_deref() == Some(uuid))
        .ok_or("Ce disque n'est plus branché.")?;
    let path = state.data_dir.join(FILE);
    // Un catalogue abîmé est perdu de toute façon : on repart de zéro plutôt que de bloquer.
    let mut stored = load(&path).unwrap_or_default();
    let fresh = disks::catalog(
        mount,
        &info.name,
        uuid,
        now,
        Some(std::time::Instant::now() + SUGGESTION_BUDGET),
        MAX_FILES,
    );
    stored.catalogs.retain(|c| c.uuid != uuid);
    stored.catalogs.push(fresh);
    save(&path, &stored)?;
    Ok(dto(&stored, plugged))
}

/// Oublie le catalogue du disque `uuid` (le disque lui-même n'est pas touché).
#[tauri::command(async)]
pub fn disk_forget(state: tauri::State<'_, AppState>, uuid: String) -> Result<DisksDto, String> {
    forget(&state, &organizer_os::disks::plugged(), &uuid)
}

pub(crate) fn forget(
    state: &AppState,
    plugged: &[(PathBuf, VolumeInfo)],
    uuid: &str,
) -> Result<DisksDto, String> {
    let path = state.data_dir.join(FILE);
    let mut stored = load(&path)?;
    stored.catalogs.retain(|c| c.uuid != uuid);
    save(&path, &stored)?;
    Ok(dto(&stored, plugged))
}

/// Cherche dans les catalogues de tous les disques, branchés ou non.
#[tauri::command(async)]
pub fn disk_search(
    state: tauri::State<'_, AppState>,
    query: String,
) -> Result<Vec<DiskHitDto>, String> {
    search(&state, &organizer_os::disks::plugged(), &query)
}

pub(crate) fn search(
    state: &AppState,
    plugged: &[(PathBuf, VolumeInfo)],
    query: &str,
) -> Result<Vec<DiskHitDto>, String> {
    let stored = load(&state.data_dir.join(FILE))?;
    Ok(disks::search(&stored.catalogs, query, 100)
        .into_iter()
        .map(|hit| DiskHitDto {
            disk: hit.catalog.name.clone(),
            uuid: hit.catalog.uuid.clone(),
            path: hit.entry.path.clone(),
            size: hit.entry.size,
            modified: hit.entry.modified,
            full: plugged
                .iter()
                .find(|(_, info)| info.uuid.as_deref() == Some(hit.catalog.uuid.as_str()))
                .map(|(mount, _)| mount.join(&hit.entry.path))
                .filter(|p| p.exists())
                .map(|p| p.to_string_lossy().into_owned()),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usb(name: &str, uuid: &str) -> VolumeInfo {
        VolumeInfo {
            name: name.into(),
            uuid: Some(uuid.into()),
            protocol: "USB".into(),
            ..VolumeInfo::default()
        }
    }

    #[test]
    fn a_catalogued_disk_is_still_searchable_once_unplugged()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let home = dir.path().canonicalize()?;
        let state = crate::tests::test_state(&home)?;
        let disk = home.join("Volumes/Archives");
        std::fs::create_dir_all(disk.join("Projets/Projet 2023"))?;
        std::fs::write(disk.join("Projets/Projet 2023/rapport final.pdf"), "pdf")?;
        std::fs::write(disk.join("vacances.jpg"), "jpg")?;
        std::fs::write(disk.join(".cache"), "caché")?;
        let plugged = vec![(disk.clone(), usb("Archives", "UUID-1"))];

        let shown = catalog(&state, &plugged, "UUID-1", std::time::SystemTime::now())?;
        assert_eq!(shown.catalogs.len(), 1);
        assert_eq!(
            shown.catalogs[0].count, 2,
            "les fichiers cachés ne sont pas notés"
        );
        assert!(shown.plugged[0].catalogued.is_some());

        // Débranché : on le trouve toujours, sans chemin complet.
        let hits = search(&state, &[], "projet 2023")?;
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].disk, "Archives");
        assert_eq!(hits[0].path, "Projets/Projet 2023/rapport final.pdf");
        assert_eq!(hits[0].full, None);
        // Branché : chemin complet pour le montrer.
        let hits = search(&state, &plugged, "projet 2023")?;
        assert!(
            hits[0]
                .full
                .as_deref()
                .is_some_and(|f| f.ends_with("rapport final.pdf"))
        );
        // Le disque n'a pas été touché.
        assert!(disk.join("Projets/Projet 2023/rapport final.pdf").exists());

        let after = forget(&state, &plugged, "UUID-1")?;
        assert!(after.catalogs.is_empty());
        assert!(search(&state, &[], "projet")?.is_empty());
        Ok(())
    }

    #[test]
    fn an_unplugged_disk_cannot_be_catalogued() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let state = crate::tests::test_state(&dir.path().canonicalize()?)?;
        let error = catalog(&state, &[], "UUID-2", std::time::SystemTime::now()).err();
        assert_eq!(error.as_deref(), Some("Ce disque n'est plus branché."));
        Ok(())
    }

    #[test]
    fn an_erased_catalogue_file_means_no_catalogue() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let state = crate::tests::test_state(&dir.path().canonicalize()?)?;
        std::fs::write(state.data_dir.join(FILE), "")?;
        assert!(status(&state, &[])?.catalogs.is_empty());
        Ok(())
    }
}
