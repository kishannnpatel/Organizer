//! Disques branchés : chaque dossier de `/Volumes`, décrit par `diskutil info` (sans droits
//! administrateur). Ailleurs que sur macOS : aucun disque connu.

use std::path::PathBuf;

use organizer_core::disks::VolumeInfo;

/// Disques externes branchés (point de montage, description), sans le disque de démarrage,
/// ni les images disque en lecture seule (installeurs), ni les volumes sans identifiant.
pub fn plugged() -> Vec<(PathBuf, VolumeInfo)> {
    #[cfg(target_os = "macos")]
    {
        let Ok(entries) = std::fs::read_dir("/Volumes") else {
            return Vec::new();
        };
        let mut out: Vec<(PathBuf, VolumeInfo)> = entries
            .flatten()
            // « Macintosh HD » est un lien vers « / ».
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|e| {
                let mount = e.path();
                let text =
                    crate::command::run("/usr/sbin/diskutil", &["info", &mount.to_string_lossy()])?;
                let info = organizer_core::disks::parse_diskutil(&text);
                (info.is_removable_disk() && info.uuid.is_some()).then_some((mount, info))
            })
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }
    #[cfg(not(target_os = "macos"))]
    {
        Vec::new()
    }
}
