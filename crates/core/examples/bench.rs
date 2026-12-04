//! Banc de vitesse des analyses, sur un faux dossier personnel créé dans un dossier
//! temporaire (jamais un vrai dossier) : `cargo run --release -p organizer-core --example bench`.
//! Option : nombre de fichiers (défaut 40 000). Affiche le temps de chaque analyse.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use organizer_core::analysis::{
    disk_usage, duplicates_in, empty_folders_until, forgotten_folders, local_files, search,
    sensitive_in, versions_in, work_sessions,
};
use organizer_core::assistant::content_search;
use organizer_core::cloud::NoCloud;
use organizer_core::forbidden::{ForbiddenRules, Platform, UserDirs};
use organizer_core::scan::{Depth, scan};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Générateur pseudo-aléatoire minimal et reproductible.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }
}

const WORDS: [&str; 12] = [
    "facture", "rapport", "devis", "notes", "cours", "photo", "budget", "contrat", "projet",
    "relevé", "courrier", "liste",
];

/// Faux dossier personnel : `files` fichiers texte répartis dans Bureau, Documents,
/// Téléchargements, avec des doublons, des versions, des gros fichiers de même taille et des
/// dossiers vides.
fn build(home: &Path, files: usize) -> Result<Vec<PathBuf>> {
    let mut rng = Lcg(7);
    let roots: Vec<PathBuf> = ["Desktop", "Documents", "Downloads"]
        .iter()
        .map(|n| home.join(n))
        .collect();
    let mut dirs = Vec::new();
    for root in &roots {
        for a in 0..12 {
            for b in 0..12 {
                let dir = root
                    .join(format!("dossier {a}"))
                    .join(format!("sous-dossier {b}"));
                fs::create_dir_all(&dir)?;
                dirs.push(dir);
            }
        }
    }
    let mut written = Vec::new();
    for i in 0..files {
        let dir = &dirs[(rng.next() as usize) % dirs.len()];
        let word = WORDS[(rng.next() as usize) % WORDS.len()];
        let name = if i % 50 == 0 {
            format!("{word} {i} (2).txt")
        } else {
            format!("{word} {i}.txt")
        };
        let size = 500 + (rng.next() as usize % 8_000);
        let line = format!("{word} numéro {i}, texte ordinaire sans rien de particulier. ");
        let body: String = line
            .repeat(size / line.len() + 1)
            .chars()
            .take(size)
            .collect();
        let path = dir.join(name);
        fs::write(&path, body)?;
        written.push(path);
    }
    // Doublons exacts : 2 % des fichiers copiés ailleurs.
    for (n, src) in written.iter().step_by(50).enumerate() {
        let dir = &dirs[(n * 7 + 3) % dirs.len()];
        if let Some(name) = src.file_name() {
            fs::copy(src, dir.join(format!("copie {}", name.to_string_lossy())))?;
        }
    }
    // Gros fichiers de même taille au contenu différent (vidéos d'un même appareil…).
    let big = 8 * 1024 * 1024;
    for n in 0..24 {
        let mut data = vec![(n % 251) as u8; big];
        data[0] = n as u8;
        fs::write(roots[n % 3].join(format!("video {n}.mov")), &data)?;
    }
    fs::write(roots[0].join("video 0 copie.mov"), {
        let mut data = vec![0u8; big];
        data[0] = 0;
        data
    })?;
    // Dossiers vides.
    for n in 0..300 {
        fs::create_dir_all(dirs[(n * 13) % dirs.len()].join(format!("vide {n}")))?;
    }
    Ok(roots)
}

/// Meilleur temps sur trois passages (le premier réchauffe le cache du disque).
fn time<T>(label: &str, f: impl Fn() -> T) -> T {
    let mut best = f64::MAX;
    for _ in 0..2 {
        let start = Instant::now();
        f();
        best = best.min(start.elapsed().as_secs_f64() * 1000.0);
    }
    let start = Instant::now();
    let out = f();
    best = best.min(start.elapsed().as_secs_f64() * 1000.0);
    println!("{label:<34} {best:>8.0} ms");
    out
}

fn main() -> Result<()> {
    let files: usize = std::env::args()
        .nth(1)
        .and_then(|n| n.parse().ok())
        .unwrap_or(40_000);
    let dir = tempfile::Builder::new()
        .prefix("organizer-bench-")
        .tempdir()?;
    let home = dir.path().canonicalize()?;
    let start = Instant::now();
    let roots = build(&home, files)?;
    println!(
        "faux dossier : {files} fichiers créés en {:.1} s",
        start.elapsed().as_secs_f64()
    );
    let rules = ForbiddenRules::new(
        Platform::current(),
        &UserDirs {
            home: home.to_string_lossy().into_owned(),
            app_data: None,
            local_app_data: None,
            system_root: None,
        },
    )?;
    let now = SystemTime::now();
    let all = time("parcours (scan des 3 dossiers)", || {
        roots
            .iter()
            .map(|r| {
                scan(r, &rules, Depth::Recursive)
                    .map(|s| s.files.len())
                    .unwrap_or(0)
            })
            .sum::<usize>()
    });
    println!("  {all} fichiers vus");
    time("liste des fichiers (local_files)", || {
        local_files(&roots, &rules, &NoCloud).len()
    });
    let (groups, _) = time("doublons", || duplicates_in(&roots, &rules, &NoCloud, None));
    println!("  {} groupes de doublons", groups.len());
    time("versions d'un fichier", || {
        versions_in(&roots, &rules, &NoCloud, None).0.len()
    });
    time("documents sensibles", || {
        sensitive_in(&roots, &rules, &NoCloud, None).0.len()
    });
    time("séances de travail", || {
        work_sessions(
            &roots,
            &rules,
            now - Duration::from_secs(86_400 * 30),
            now,
            Duration::from_secs(3_600),
            None,
        )
        .0
        .len()
    });
    time("dossiers vides", || {
        empty_folders_until(&home, &rules, None)
            .map(|r| r.0.len())
            .unwrap_or(0)
    });
    time("dossiers oubliés (Documents)", || {
        forgotten_folders(&roots[1], &rules, Duration::from_secs(86_400 * 180), now)
            .map(|r| r.len())
            .unwrap_or(0)
    });
    time("espace disque", || {
        disk_usage(&home, &rules).map(|u| u.total).unwrap_or(0)
    });
    time("recherche par nom", || {
        search(&home, &rules, "facture 12")
            .map(|r| r.len())
            .unwrap_or(0)
    });
    time("recherche dans le contenu (absent)", || {
        content_search(&home, &rules, "phrase introuvable", 20)
            .map(|r| r.len())
            .unwrap_or(0)
    });
    Ok(())
}
