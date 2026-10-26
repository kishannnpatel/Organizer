//! Catalogue des disques externes : une fois débranché, un disque ne dit plus ce qu'il
//! contient. Organizer note, à la demande, le nom, la taille et la date de chaque fichier
//! (jamais leur contenu), pour répondre plus tard à « sur quel disque est mon projet ? ».
//! Lecture seule sur le disque ; le catalogue est gardé dans les données de l'application.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::analysis::{query_terms, relevance};
use crate::policy::fold;

/// Ce que `diskutil info` dit d'un volume.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VolumeInfo {
    pub name: String,
    pub uuid: Option<String>,
    /// « USB », « Thunderbolt », « Disk Image »…
    pub protocol: String,
    pub read_only: bool,
    pub internal: bool,
    pub total: Option<u64>,
}

impl VolumeInfo {
    /// Un disque que l'on branche et débranche : externe, et pas une image disque en lecture
    /// seule (un installeur `.dmg` ouvert).
    pub fn is_removable_disk(&self) -> bool {
        !self.internal && !(self.protocol == "Disk Image" && self.read_only)
    }
}

/// Lit la sortie de `diskutil info <volume>` (« Volume Name: Sauvegarde »…).
pub fn parse_diskutil(text: &str) -> VolumeInfo {
    let mut info = VolumeInfo::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "Volume Name" => info.name = value.to_owned(),
            "Volume UUID" => info.uuid = Some(value.to_owned()).filter(|v| !v.is_empty()),
            "Protocol" => info.protocol = value.to_owned(),
            "Volume Read-Only" => info.read_only = value.starts_with("Yes"),
            "Device Location" => info.internal = value == "Internal",
            "Volume Total Space" | "Disk Size" if info.total.is_none() => {
                // « 44.0 MB (44040192 Bytes) (exactly …) »
                info.total = value
                    .split_once('(')
                    .and_then(|(_, rest)| rest.split_whitespace().next())
                    .and_then(|n| n.parse().ok());
            }
            _ => {}
        }
    }
    info
}

/// Un fichier noté dans le catalogue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Chemin depuis la racine du disque.
    pub path: String,
    pub size: u64,
    /// Date de modification (secondes depuis 1970).
    pub modified: u64,
}

/// Le catalogue d'un disque.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Catalog {
    pub name: String,
    /// Identifiant du volume : reconnaît le disque même renommé.
    pub uuid: String,
    pub at_unix: u64,
    /// Faux si le parcours a été arrêté (temps ou nombre de fichiers) : catalogue partiel.
    pub complete: bool,
    pub files: Vec<Entry>,
}

fn unix(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Parcourt `mount` et note chaque fichier (nom, taille, date), sans rien lire ni modifier.
/// Éléments cachés ignorés ; un paquet (application, bibliothèque…) compte pour un ; aucun
/// lien suivi, aucun autre volume traversé. Arrêt à `deadline` ou à `limit` fichiers.
pub fn catalog(
    mount: &Path,
    name: &str,
    uuid: &str,
    now: SystemTime,
    deadline: Option<std::time::Instant>,
    limit: usize,
) -> Catalog {
    let mut files = Vec::new();
    let mut complete = true;
    let mut walker = walkdir::WalkDir::new(mount)
        .follow_links(false)
        .same_file_system(true)
        .min_depth(1)
        .sort_by_file_name()
        .into_iter();
    while let Some(entry) = walker.next() {
        if files.len() >= limit || deadline.is_some_and(|d| std::time::Instant::now() > d) {
            complete = false;
            break;
        }
        let Ok(entry) = entry else {
            continue;
        };
        let hidden = entry.file_name().to_string_lossy().starts_with('.');
        let package = entry.file_type().is_dir()
            && entry
                .path()
                .extension()
                .and_then(|e| crate::forbidden::package_reason(&e.to_string_lossy()))
                .is_some();
        if hidden || package {
            if entry.file_type().is_dir() {
                walker.skip_current_dir();
            }
            if hidden {
                continue;
            }
        } else if !entry.file_type().is_file() {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let Ok(relative) = entry.path().strip_prefix(mount) else {
            continue;
        };
        files.push(Entry {
            path: relative.to_string_lossy().into_owned(),
            size: meta.len(),
            modified: meta.modified().map_or(0, unix),
        });
    }
    Catalog {
        name: name.to_owned(),
        uuid: uuid.to_owned(),
        at_unix: unix(now),
        complete,
        files,
    }
}

/// Un disque catalogué, et son point de montage s'il est branché.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownDisk {
    pub catalog: Catalog,
    pub mount: Option<std::path::PathBuf>,
}

/// Une trouvaille : catalogue, fichier, pertinence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit<'a> {
    pub catalog: &'a Catalog,
    pub entry: &'a Entry,
    pub score: u32,
}

/// Cherche `query` dans les noms et dossiers de tous les catalogues (accents et majuscules
/// ignorés, rapprochements de sens), du plus pertinent au moins pertinent, `max` au plus.
pub fn search<'a>(
    catalogs: impl IntoIterator<Item = &'a Catalog>,
    query: &str,
    max: usize,
) -> Vec<Hit<'a>> {
    let terms = query_terms(query);
    if terms.is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<Hit> = catalogs
        .into_iter()
        .flat_map(|catalog| {
            catalog.files.iter().filter_map(|entry| {
                let score = relevance(&fold(&entry.path), &terms);
                (score > 0).then_some(Hit {
                    catalog,
                    entry,
                    score,
                })
            })
        })
        .collect();
    hits.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| b.entry.modified.cmp(&a.entry.modified))
    });
    hits.truncate(max);
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diskutil_is_understood() {
        let usb = "   Volume Name:               Sauvegarde\n\
                   Mount Point:               /Volumes/Sauvegarde\n\
                   Protocol:                  USB\n\
                   Volume UUID:               6B7A2C10-1111\n\
                   Volume Total Space:        1.0 TB (1000204886016 Bytes) (exactly 1953525168 512-Byte-Units)\n\
                   Volume Read-Only:          No\n\
                   Device Location:           External\n";
        let info = parse_diskutil(usb);
        assert_eq!(info.name, "Sauvegarde");
        assert_eq!(info.uuid.as_deref(), Some("6B7A2C10-1111"));
        assert_eq!(info.total, Some(1_000_204_886_016));
        assert!(info.is_removable_disk());

        let installer = "   Volume Name: Organizer\n   Protocol: Disk Image\n   Volume Read-Only: Yes (read-only mount flag set)\n   Device Location: External\n";
        assert!(!parse_diskutil(installer).is_removable_disk());
        let boot = "   Volume Name: Macintosh HD\n   Protocol: Apple Fabric\n   Device Location: Internal\n";
        assert!(!parse_diskutil(boot).is_removable_disk());
    }
}
