//! Espace Photographe, incrément P1 : règles d'utilisation (features/photo.feature).
//! Tout se passe dans des dossiers temporaires.

use organizer_core::photo::rules::{self, AcceptError, Acceptance, CURRENT_VERSION};

type TestResult = Result<(), Box<dyn std::error::Error>>;

// 2026-10-11 à 14:05:09 UTC.
const NOW: u64 = 1_791_727_509;

// Scenario: Les règles s'affichent avant le mot de passe
#[test]
fn never_accepted_rules_are_shown_and_reading_creates_nothing() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("photo").join("regles.json");
    let accepted = rules::load(&path);
    assert_eq!(accepted, None);
    assert!(rules::needs_acceptance(accepted.as_ref()));
    // Scenario: Refuser les règles : lire l'état ne crée ni dossier ni fichier.
    assert!(!dir.path().join("photo").exists());
    Ok(())
}

// Scenario: Accepter après lecture complète
#[test]
fn accepting_records_only_the_version_and_the_date() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("photo").join("regles.json");
    let acceptance = rules::accept(&path, CURRENT_VERSION, NOW)?;
    assert_eq!(acceptance.date, "2026-10-11T14:05:09Z");
    assert_eq!(rules::load(&path), Some(acceptance));
    assert!(!rules::needs_acceptance(rules::load(&path).as_ref()));
    // Rien d'autre que la version et la date.
    let stored: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
    let keys: Vec<&String> = stored.as_object().ok_or("objet attendu")?.keys().collect();
    assert_eq!(keys, ["date", "version"]);
    Ok(())
}

// Scenario: Nouvelle version des règles
#[test]
fn an_older_accepted_version_must_be_accepted_again() {
    let old = Acceptance {
        version: CURRENT_VERSION - 1,
        date: "2026-01-01T00:00:00Z".into(),
    };
    assert!(rules::needs_acceptance(Some(&old)));
    let current = Acceptance {
        version: CURRENT_VERSION,
        ..old
    };
    assert!(!rules::needs_acceptance(Some(&current)));
}

#[test]
fn only_the_rules_in_force_can_be_accepted() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("photo").join("regles.json");
    assert_eq!(
        rules::accept(&path, CURRENT_VERSION + 1, NOW),
        Err(AcceptError::WrongVersion {
            shown: CURRENT_VERSION + 1,
            current: CURRENT_VERSION
        })
    );
    assert!(!path.exists());
    Ok(())
}

#[test]
fn an_emptied_or_damaged_record_means_the_rules_are_asked_again() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("regles.json");
    std::fs::write(&path, "")?;
    assert!(rules::needs_acceptance(rules::load(&path).as_ref()));
    std::fs::write(&path, "{\"version\":")?;
    assert!(rules::needs_acceptance(rules::load(&path).as_ref()));
    Ok(())
}

#[test]
fn dates_are_iso_8601_utc() {
    assert_eq!(rules::iso_utc(0), "1970-01-01T00:00:00Z");
    assert_eq!(rules::iso_utc(86_399), "1970-01-01T23:59:59Z");
    assert_eq!(rules::iso_utc(951_782_400), "2000-02-29T00:00:00Z");
}

// ---------------------------------------------------------------------------------------
// P2 : verrou et coffre chiffré
// ---------------------------------------------------------------------------------------

use organizer_core::photo::lock::{FREE_ATTEMPTS, KdfParams, Lock, LockError};
use organizer_core::photo::vault::Vault;

/// Argon2id au minimum : les tests vérifient la logique, pas la résistance.
const FAST: KdfParams = KdfParams {
    m_kib: 32,
    t: 1,
    p: 1,
};
const PASSWORD: &str = "séance-mariage-2026";

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// Toutes les octets écrits par l'espace, fichier par fichier.
fn all_bytes(dir: &std::path::Path) -> Vec<u8> {
    walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .flat_map(|e| std::fs::read(e.path()).unwrap_or_default())
        .collect()
}

#[test]
fn a_password_of_less_than_12_characters_is_refused() -> TestResult {
    let dir = tempfile::tempdir()?;
    let lock = Lock::new(&dir.path().join("photo"));
    // 11 caractères, mais plus de 12 octets (accents) : ce sont les caractères qui comptent.
    assert_eq!(
        lock.create("éééééééééée", FAST).map(|_| ()),
        Err(LockError::TooShort { min: 12 })
    );
    assert!(!lock.has_password());
    Ok(())
}

// Scenario: L'espace est verrouillé
#[test]
fn the_password_unlocks_and_nothing_secret_is_written_in_clear() -> TestResult {
    let dir = tempfile::tempdir()?;
    let space = dir.path().join("photo");
    let lock = Lock::new(&space);
    let created = lock.create(PASSWORD, FAST)?;
    Vault::new(&lock.vault_dir(), &created).write("reglages", b"{\"verrou_minutes\":10}")?;
    assert!(lock.has_password());
    assert_eq!(
        lock.create(PASSWORD, FAST).map(|_| ()),
        Err(LockError::AlreadyCreated)
    );

    let unlocked = lock.unlock(PASSWORD, NOW)?;
    assert_eq!(
        Vault::new(&lock.vault_dir(), &unlocked)
            .read("reglages")
            .as_deref(),
        Some(&b"{\"verrou_minutes\":10}"[..])
    );
    // Ni le mot de passe ni aucun réglage en clair sur le disque.
    let disk = all_bytes(&space);
    assert!(!contains(&disk, PASSWORD.as_bytes()));
    assert!(!contains(&disk, b"verrou_minutes"));
    Ok(())
}

#[test]
fn a_wrong_password_opens_nothing() -> TestResult {
    let dir = tempfile::tempdir()?;
    let lock = Lock::new(&dir.path().join("photo"));
    let key = lock.create(PASSWORD, FAST)?;
    Vault::new(&lock.vault_dir(), &key).write("reglages", b"secret")?;
    assert_eq!(
        lock.unlock("séance-mariage-2025", NOW).map(|_| ()),
        Err(LockError::WrongPassword)
    );
    assert_eq!(lock.failures(), 1);
    // Le même mot de passe saisi avec des accents décomposés (NFD) déverrouille quand même.
    let decomposed = "se\u{301}ance-mariage-2026";
    assert!(lock.unlock(decomposed, NOW).is_ok());
    assert_eq!(lock.failures(), 0);
    Ok(())
}

#[test]
fn after_several_failures_each_new_attempt_waits_longer() -> TestResult {
    let dir = tempfile::tempdir()?;
    let lock = Lock::new(&dir.path().join("photo"));
    lock.create(PASSWORD, FAST)?;
    for _ in 0..FREE_ATTEMPTS {
        assert_eq!(
            lock.unlock("mauvais mot de passe", NOW).map(|_| ()),
            Err(LockError::WrongPassword)
        );
    }
    // 3 échecs : 1 s d'attente ; même le bon mot de passe est refusé sans calcul.
    assert_eq!(lock.wait_secs(NOW), 1);
    assert_eq!(
        lock.unlock(PASSWORD, NOW).map(|_| ()),
        Err(LockError::TooSoon { wait_secs: 1 })
    );
    assert_eq!(
        lock.unlock("mauvais mot de passe", NOW + 1).map(|_| ()),
        Err(LockError::WrongPassword)
    );
    assert_eq!(lock.wait_secs(NOW + 1), 2);
    assert_eq!(
        lock.unlock("mauvais mot de passe", NOW + 3).map(|_| ()),
        Err(LockError::WrongPassword)
    );
    assert_eq!(lock.wait_secs(NOW + 3), 4);
    // Le bon mot de passe, une fois le délai passé, remet le compteur à zéro.
    assert!(lock.unlock(PASSWORD, NOW + 7).is_ok());
    assert_eq!(lock.wait_secs(NOW + 7), 0);
    Ok(())
}

// Scenario: Les caches sont chiffrés
#[test]
fn a_thumbnail_in_the_vault_is_not_readable_on_disk() -> TestResult {
    let dir = tempfile::tempdir()?;
    let lock = Lock::new(&dir.path().join("photo"));
    let key = lock.create(PASSWORD, FAST)?;
    // Une « miniature » JPEG : marqueur de début FF D8 FF et en-tête JFIF.
    let thumbnail = [
        &[0xFF, 0xD8, 0xFF, 0xE0][..],
        b"\x00\x10JFIF\x00",
        &[0x42; 256],
    ]
    .concat();
    let vault = Vault::new(&lock.vault_dir(), &key);
    vault.write("miniature-0001", &thumbnail)?;
    vault.write("miniature-0002", &thumbnail)?;
    let one = std::fs::read(lock.vault_dir().join("miniature-0001"))?;
    let two = std::fs::read(lock.vault_dir().join("miniature-0002"))?;
    assert!(!contains(&one, b"JFIF") && !one.starts_with(&[0xFF, 0xD8]));
    // Même contenu, chiffrés différemment (nonce aléatoire) : rien ne trahit deux doublons.
    assert_ne!(one, two);
    // Un octet modifié sur le disque : le coffre refuse de le lire.
    let mut tampered = one.clone();
    let last = tampered.len() - 1;
    tampered[last] ^= 1;
    std::fs::write(lock.vault_dir().join("miniature-0001"), tampered)?;
    assert_eq!(vault.read("miniature-0001"), None);
    assert_eq!(
        vault.read("miniature-0002").as_deref(),
        Some(&thumbnail[..])
    );
    // Les noms du coffre ne peuvent pas sortir de son dossier.
    assert!(vault.write("../evasion", b"x").is_err());
    Ok(())
}

// Scenario: Réinitialiser sans perdre de photos
#[test]
fn resetting_erases_the_vault_but_never_a_photo() -> TestResult {
    let dir = tempfile::tempdir()?;
    let photos = dir.path().join("Photos").join("2026");
    std::fs::create_dir_all(&photos)?;
    std::fs::write(photos.join("DSC0001.ARW"), b"raw")?;
    std::fs::write(photos.join("DSC0001.xmp"), b"<x:xmpmeta/>")?;
    let lock = Lock::new(&dir.path().join("photo"));
    let key = lock.create(PASSWORD, FAST)?;
    Vault::new(&lock.vault_dir(), &key).write("miniature-0001", b"pixels")?;

    lock.reset()?;
    assert!(!lock.has_password());
    assert_eq!(
        lock.unlock(PASSWORD, NOW).map(|_| ()),
        Err(LockError::NotCreated)
    );
    // L'ancienne clé ne lit plus rien : le coffre a été vidé.
    assert_eq!(
        Vault::new(&lock.vault_dir(), &key).read("miniature-0001"),
        None
    );
    assert_eq!(std::fs::read(photos.join("DSC0001.ARW"))?, b"raw");
    assert_eq!(std::fs::read(photos.join("DSC0001.xmp"))?, b"<x:xmpmeta/>");
    // Un nouveau mot de passe peut être créé ensuite.
    assert!(lock.create("un autre mot de passe", FAST).is_ok());
    Ok(())
}

/// Mesure de la durée d'argon2id avec le réglage de l'app (`cargo test --release -- --ignored`).
#[test]
#[ignore = "mesure, pas un test : lancée à la main en --release"]
fn measure_the_app_kdf_duration() -> TestResult {
    let dir = tempfile::tempdir()?;
    let lock = Lock::new(&dir.path().join("photo"));
    lock.create(PASSWORD, KdfParams::APP)?;
    let start = std::time::Instant::now();
    lock.unlock(PASSWORD, NOW)?;
    println!("argon2id {:?} : {:?}", KdfParams::APP, start.elapsed());
    Ok(())
}

// ---------------------------------------------------------------------------------------
// P3 : import vérifié depuis une carte
// ---------------------------------------------------------------------------------------

use organizer_core::forbidden::{ForbiddenRules, Platform, UserDirs};
use organizer_core::photo::import::{self, ImportIndex, Kind};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Dossier temporaire au nom visible (les dossiers cachés sont des zones interdites).
fn visible_tempdir() -> std::io::Result<tempfile::TempDir> {
    tempfile::Builder::new()
        .prefix("organizer-photo-")
        .tempdir()
}

fn rules_for(home: &Path) -> Result<ForbiddenRules, Box<dyn std::error::Error>> {
    Ok(ForbiddenRules::new(
        Platform::current(),
        &UserDirs {
            home: home.to_string_lossy().into_owned(),
            app_data: None,
            local_app_data: None,
            system_root: None,
        },
    )?)
}

/// Fausse carte SD : `raws` fichiers ARW dans DCIM, `videos` MP4 dans PRIVATE/M4ROOT/CLIP
/// (comme un Sony), plus les fichiers cachés que macOS ajoute. Contenus tous différents.
fn fake_card(root: &Path, raws: usize, videos: usize, seed: &str) -> std::io::Result<()> {
    let dcim = root.join("DCIM").join("100MSDCF");
    let clips = root.join("PRIVATE").join("M4ROOT").join("CLIP");
    std::fs::create_dir_all(&dcim)?;
    std::fs::create_dir_all(&clips)?;
    for i in 1..=raws {
        std::fs::write(
            dcim.join(format!("DSC{i:05}.ARW")),
            format!("raw {seed} {i}"),
        )?;
    }
    for i in 1..=videos {
        std::fs::write(
            clips.join(format!("C{i:04}.MP4")),
            format!("video {seed} {i}"),
        )?;
    }
    std::fs::create_dir_all(root.join(".Trashes"))?;
    std::fs::write(
        root.join(".Trashes").join("DSC99999.ARW"),
        "corbeille de la carte",
    )?;
    std::fs::write(dcim.join("._DSC00001.ARW"), "métadonnées macOS")?;
    std::fs::write(root.join("DCIM").join("notes.txt"), "pas une photo")?;
    Ok(())
}

/// Empreinte, date et taille de chaque fichier d'un dossier (pour prouver qu'il n'a pas bougé).
fn snapshot(root: &Path) -> BTreeMap<PathBuf, (String, std::time::SystemTime)> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            let hash = organizer_core::exec::file_hash(e.path()).unwrap_or_default();
            let modified = e
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .unwrap_or(std::time::UNIX_EPOCH);
            (e.path().to_path_buf(), (hash, modified))
        })
        .collect()
}

fn files_under(root: &Path) -> Vec<PathBuf> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(walkdir::DirEntry::into_path)
        .collect()
}

#[test]
fn a_card_is_recognised_by_its_dcim_folder() -> TestResult {
    let volumes = visible_tempdir()?;
    std::fs::create_dir_all(volumes.path().join("NIKON D850").join("DCIM"))?;
    std::fs::create_dir_all(volumes.path().join("Sauvegardes"))?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        volumes.path().join("NIKON D850"),
        volumes.path().join("Macintosh HD"),
    )?;
    let cards = import::find_cards(volumes.path());
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].name, "NIKON D850");
    Ok(())
}

// Scenario: Import vérifié qui ne touche pas la carte
#[test]
fn importing_copies_and_verifies_every_file_and_leaves_the_card_untouched() -> TestResult {
    let home = visible_tempdir()?;
    let card = home.path().join("CARTE");
    fake_card(&card, 200, 10, "a")?;
    let before = snapshot(&card);
    let dest = home.path().join("Photos");
    let rules = rules_for(home.path())?;
    let mut index = ImportIndex::default();

    let plan = import::plan(&card, &dest, "Mariage / Durand", 7200, &index);
    assert_eq!(plan.to_copy().count(), 210, "ni fichiers cachés, ni texte");
    assert_eq!(
        plan.files
            .iter()
            .filter(|f| f.source.kind == Kind::Video)
            .count(),
        10
    );
    let mut calls = 0;
    let report = import::run(&plan, &mut index, &rules, |done, total| {
        calls += 1;
        assert!(done <= total);
    });
    assert_eq!(
        (report.copied, report.already, report.errors.len()),
        (210, 0, 0)
    );
    assert_eq!(calls, 210);
    assert_eq!(index.len(), 210);

    // La carte est identique, octet pour octet et date pour date.
    assert_eq!(snapshot(&card), before);
    // Chaque copie a l'empreinte de son original, dans RAW/ ou Vidéos/ du bon jour.
    let copies = files_under(&dest);
    assert_eq!(copies.len(), 210);
    let folders = plan.folders();
    assert!(folders.iter().all(|f| {
        f.file_name()
            .is_some_and(|n| n.to_string_lossy().ends_with(" Mariage  Durand"))
    }));
    for planned in &plan.files {
        let name = planned.source.path.file_name().ok_or("nom")?;
        let copy = planned.dest_dir.join(name);
        assert_eq!(
            organizer_core::exec::file_hash(&copy)?,
            organizer_core::exec::file_hash(&planned.source.path)?
        );
        let expected = if planned.source.kind == Kind::Video {
            "Vidéos"
        } else {
            "RAW"
        };
        assert!(planned.dest_dir.ends_with(expected));
    }
    // Aucun fichier temporaire ne reste.
    assert!(
        copies
            .iter()
            .all(|p| !p.to_string_lossy().contains("organizer-partial"))
    );
    Ok(())
}

// Scenario: Import déjà fait
#[test]
fn importing_the_same_card_again_copies_nothing() -> TestResult {
    let home = visible_tempdir()?;
    let card = home.path().join("CARTE");
    fake_card(&card, 20, 2, "a")?;
    let dest = home.path().join("Photos");
    let rules = rules_for(home.path())?;
    let mut index = ImportIndex::default();
    let first = import::plan(&card, &dest, "Séance", 0, &index);
    import::run(&first, &mut index, &rules, |_, _| {});

    let again = import::plan(&card, &dest, "Séance", 0, &index);
    assert_eq!(again.to_copy().count(), 0);
    let report = import::run(&again, &mut index, &rules, |_, _| {});
    assert_eq!((report.copied, report.already), (0, 22));
    assert_eq!(files_under(&dest).len(), 22);

    // Même sans index (perdu, réinitialisé), un fichier identique déjà à sa place n'est pas recopié.
    let mut fresh = ImportIndex::default();
    let report = import::run(
        &import::plan(&card, &dest, "Séance", 0, &fresh),
        &mut fresh,
        &rules,
        |_, _| {},
    );
    assert_eq!((report.copied, report.already), (0, 22));
    assert_eq!(files_under(&dest).len(), 22);
    Ok(())
}

#[test]
fn another_card_with_the_same_file_names_never_overwrites() -> TestResult {
    let home = visible_tempdir()?;
    let dest = home.path().join("Photos");
    let rules = rules_for(home.path())?;
    let mut index = ImportIndex::default();
    let (one, two) = (home.path().join("UNE"), home.path().join("DEUX"));
    fake_card(&one, 3, 0, "première")?;
    fake_card(&two, 3, 0, "seconde")?;
    for card in [&one, &two] {
        let plan = import::plan(card, &dest, "Séance", 0, &index);
        let report = import::run(&plan, &mut index, &rules, |_, _| {});
        assert_eq!(report.copied, 3);
    }
    // Les deux DSC00001.ARW existent, le second sous « DSC00001 (2).ARW ».
    let names: Vec<String> = files_under(&dest)
        .iter()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    assert!(
        names.contains(&"DSC00001.ARW".to_owned())
            && names.contains(&"DSC00001 (2).ARW".to_owned())
    );
    Ok(())
}

#[test]
fn a_partial_copy_left_by_a_crash_is_never_counted_and_is_replaced() -> TestResult {
    let home = visible_tempdir()?;
    let card = home.path().join("CARTE");
    fake_card(&card, 1, 0, "a")?;
    let dest = home.path().join("Photos");
    let index = ImportIndex::default();
    let plan = import::plan(&card, &dest, "Séance", 0, &index);
    let dir = &plan.files[0].dest_dir;
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join(".DSC00001.ARW.organizer-partial"), "ra")?; // copie coupée
    let mut index = index;
    let report = import::run(&plan, &mut index, &rules_for(home.path())?, |_, _| {});
    assert_eq!(report.copied, 1);
    assert_eq!(
        std::fs::read_to_string(dir.join("DSC00001.ARW"))?,
        "raw a 1"
    );
    assert!(!dir.join(".DSC00001.ARW.organizer-partial").exists());
    Ok(())
}

#[test]
fn a_forbidden_destination_is_refused() -> TestResult {
    let home = visible_tempdir()?;
    let card = home.path().join("CARTE");
    fake_card(&card, 1, 0, "a")?;
    let mut index = ImportIndex::default();
    // Un dossier caché est une zone interdite (THREATS F2) : rien n'y est copié.
    let plan = import::plan(
        &card,
        &home.path().join(".cachee").join("Photos"),
        "Séance",
        0,
        &index,
    );
    let report = import::run(&plan, &mut index, &rules_for(home.path())?, |_, _| {});
    assert_eq!((report.copied, report.errors.len()), (0, 1));
    assert!(report.errors[0].1.contains("interdite"));
    Ok(())
}

#[test]
fn session_names_become_safe_folder_names() {
    assert_eq!(
        import::session_folder_name("  Mariage / Durand  "),
        "Mariage  Durand"
    );
    assert_eq!(import::session_folder_name("../.."), "Séance");
    assert_eq!(import::session_folder_name(""), "Séance");
    assert_eq!(import::session_folder_name(".cachée"), "cachée");
}

// ---------------------------------------------------------------------------------------
// P4 : lecture rapide (noms du cache)
// ---------------------------------------------------------------------------------------

#[test]
fn cache_names_are_stable_but_reveal_nothing() -> TestResult {
    let dir = tempfile::tempdir()?;
    let lock = Lock::new(&dir.path().join("photo"));
    let key = lock.create(PASSWORD, FAST)?;
    let vault = Vault::new(&lock.vault_dir(), &key);
    let id =
        "/Users/k/Pictures/Photos/2026/2026-10-11 Mariage/RAW/DSC00001.ARW|24000000|1791727509";
    let name = vault.name_for("mini", id);
    assert_eq!(name, vault.name_for("mini", id));
    assert_ne!(name, vault.name_for("mini", &id.replace("00001", "00002")));
    assert!(!name.contains("DSC") && !name.contains("Mariage"));
    vault.write(&name, b"miniature")?;
    assert_eq!(vault.read(&name).as_deref(), Some(&b"miniature"[..]));
    // Une autre clé (après réinitialisation) donne d'autres noms.
    lock.reset()?;
    let other = lock.create("un autre mot de passe", FAST)?;
    assert_ne!(
        Vault::new(&lock.vault_dir(), &other).name_for("mini", id),
        name
    );
    Ok(())
}

// ---------------------------------------------------------------------------------------
// P5 et P6 : tri au clavier, paires RAW + JPEG
// ---------------------------------------------------------------------------------------

use organizer_core::photo::cull::{self, Action, Choice, Filter, Label, Mark, Marks};

#[test]
fn keys_keep_reject_unset_stars_and_labels() {
    let mark = Mark::default();
    let kept = mark.apply(Action::from_key("p").unwrap_or(Action::Unset));
    assert_eq!(kept.choice, Choice::Keep);
    let rejected = kept.apply(Action::from_key("X").unwrap_or(Action::Unset));
    assert_eq!(rejected.choice, Choice::Reject);
    assert_eq!(rejected.apply(Action::Unset).choice, Choice::Undecided);
    let starred = mark.apply(Action::Stars(4));
    assert_eq!((starred.stars, starred.choice), (4, Choice::Undecided));
    // 6 pose le rouge, 6 encore l'enlève ; 7 remplace par le jaune.
    let red = mark.apply(Action::from_key("6").unwrap_or(Action::Unset));
    assert_eq!(red.label, Some(Label::Red));
    assert_eq!(red.apply(Action::Label(Label::Red)).label, None);
    assert_eq!(
        red.apply(Action::Label(Label::Yellow)).label,
        Some(Label::Yellow)
    );
    assert_eq!(Action::from_key("z"), None);
}

#[test]
fn filters_show_what_was_asked() {
    let kept = Mark::default().apply(Action::Keep).apply(Action::Stars(3));
    let rejected = Mark::default().apply(Action::Reject);
    assert!(Filter::Kept.matches(kept) && !Filter::Kept.matches(rejected));
    assert!(Filter::Rejected.matches(rejected));
    assert!(Filter::Undecided.matches(Mark::default()));
    assert!(Filter::MinStars(3).matches(kept) && !Filter::MinStars(4).matches(kept));
    assert!(Filter::All.matches(rejected));
}

fn source(path: &str, kind: import::Kind, modified: u64) -> import::SourceFile {
    import::SourceFile {
        path: PathBuf::from(path),
        kind,
        size: 1,
        modified,
    }
}

// Scenario: Les paires RAW et JPEG restent liées
#[test]
fn a_raw_and_its_jpeg_are_one_photo_and_a_reject_marks_both() {
    let files = vec![
        source("/s/RAW/DSC0001.ARW", import::Kind::Raw, 1),
        source("/s/JPEG/DSC0001.JPG", import::Kind::Image, 1),
        source("/s/RAW/DSC0002.ARW", import::Kind::Raw, 2),
        source("/s/Vidéos/C0001.MP4", import::Kind::Video, 3),
        source("/autre/DSC0001.JPG", import::Kind::Image, 4),
    ];
    let shots = cull::shots(files);
    assert_eq!(
        shots.len(),
        4,
        "la paire compte pour une photo, l'homonyme d'une autre séance non"
    );
    let pair = &shots[0];
    assert_eq!(
        pair.main.path,
        PathBuf::from("/s/RAW/DSC0001.ARW"),
        "le RAW fournit l'aperçu"
    );
    assert_eq!(pair.members.len(), 2);

    let mut marks = Marks::default();
    marks.apply(&pair.members, Action::Reject);
    assert_eq!(
        marks.get(Path::new("/s/RAW/DSC0001.ARW")).choice,
        Choice::Reject
    );
    assert_eq!(
        marks.get(Path::new("/s/JPEG/DSC0001.JPG")).choice,
        Choice::Reject
    );
    assert_eq!(
        marks.get(Path::new("/autre/DSC0001.JPG")).choice,
        Choice::Undecided
    );
    // Annuler le choix les remet tous deux comme avant.
    marks.apply(&pair.members, Action::Unset);
    assert_eq!(marks, Marks::default());
}

#[test]
fn a_raw_and_jpeg_side_by_side_in_one_folder_are_paired_too() {
    let shots = cull::shots(vec![
        source("/carte/DCIM/IMG_0001.CR3", import::Kind::Raw, 1),
        source("/carte/DCIM/IMG_0001.JPG", import::Kind::Image, 1),
    ]);
    assert_eq!(shots.len(), 1);
    assert_eq!(shots[0].members.len(), 2);
}

// ---------------------------------------------------------------------------------------
// P7 : netteté — jeu de test généré, avec la bonne réponse attendue
// ---------------------------------------------------------------------------------------

use organizer_core::photo::quality::{self, FaceBox, Gray, Zone};

/// Générateur pseudo-aléatoire déterministe (xorshift) : le même jeu à chaque exécution.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Scène nette : rectangles et traits à bords francs, sur un fond en dégradé.
fn sharp_scene(width: usize, height: usize, seed: u64) -> Gray {
    let mut rng = Rng(seed);
    let mut pixels: Vec<u8> = (0..width * height)
        .map(|i| (60 + (i % width) * 80 / width) as u8)
        .collect();
    for _ in 0..140 {
        let (x, y) = (rng.below(width), rng.below(height));
        let (w, h) = (4 + rng.below(width / 10), 4 + rng.below(height / 10));
        let shade = rng.below(256) as u8;
        for yy in y..(y + h).min(height) {
            for xx in x..(x + w).min(width) {
                pixels[yy * width + xx] = shade;
            }
        }
    }
    Gray {
        width,
        height,
        pixels,
    }
}

/// Flou gaussien séparable de rayon 3σ.
fn gaussian(img: &Gray, sigma: f64) -> Gray {
    let radius = (3.0 * sigma).ceil() as i64;
    let kernel: Vec<f64> = (-radius..=radius)
        .map(|i| (-(i * i) as f64 / (2.0 * sigma * sigma)).exp())
        .collect();
    let total: f64 = kernel.iter().sum();
    let (w, h) = (img.width as i64, img.height as i64);
    let pass = |src: &[f64], horizontal: bool| -> Vec<f64> {
        let mut out = vec![0.0; src.len()];
        for y in 0..h {
            for x in 0..w {
                let mut sum = 0.0;
                for (k, weight) in kernel.iter().enumerate() {
                    let d = k as i64 - radius;
                    let (sx, sy) = if horizontal {
                        ((x + d).clamp(0, w - 1), y)
                    } else {
                        (x, (y + d).clamp(0, h - 1))
                    };
                    sum += weight * src[(sy * w + sx) as usize];
                }
                out[(y * w + x) as usize] = sum / total;
            }
        }
        out
    };
    let src: Vec<f64> = img.pixels.iter().map(|p| f64::from(*p)).collect();
    let out = pass(&pass(&src, true), false);
    Gray {
        width: img.width,
        height: img.height,
        pixels: out
            .iter()
            .map(|v| v.round().clamp(0.0, 255.0) as u8)
            .collect(),
    }
}

/// Flou de bougé horizontal sur `length` pixels.
fn motion(img: &Gray, length: usize) -> Gray {
    let (w, h) = (img.width, img.height);
    let mut pixels = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let sum: usize = (0..length)
                .map(|d| usize::from(img.pixels[y * w + (x + d).min(w - 1)]))
                .sum();
            pixels[y * w + x] = (sum / length) as u8;
        }
    }
    Gray {
        width: w,
        height: h,
        pixels,
    }
}

/// « Faible profondeur de champ » : le centre (sujet) net, le reste très flou.
fn shallow_depth(sharp: &Gray) -> Gray {
    let blurred = gaussian(sharp, 4.0);
    let (w, h) = (sharp.width, sharp.height);
    let mut pixels = blurred.pixels.clone();
    for y in h * 3 / 8..h * 5 / 8 {
        for x in w * 3 / 8..w * 5 / 8 {
            pixels[y * w + x] = sharp.pixels[y * w + x];
        }
    }
    Gray {
        width: w,
        height: h,
        pixels,
    }
}

fn noisy(img: &Gray, amount: usize, seed: u64) -> Gray {
    let mut rng = Rng(seed);
    let pixels = img
        .pixels
        .iter()
        .map(|p| {
            (i64::from(*p) + rng.below(2 * amount + 1) as i64 - amount as i64).clamp(0, 255) as u8
        })
        .collect();
    Gray {
        width: img.width,
        height: img.height,
        pixels,
    }
}

fn subject_face() -> FaceBox {
    FaceBox {
        x: 0.4,
        y: 0.4,
        w: 0.2,
        h: 0.2,
        left_eye: vec![],
        right_eye: vec![],
    }
}

// Scenarios: Arrière-plan flou volontaire ; Photo vraiment floue
#[test]
fn sharpness_flags_real_blur_but_not_an_intentionally_blurred_background() {
    let threshold = quality::DEFAULT_BLUR_THRESHOLD;
    let mut rows = Vec::new();
    for seed in [1u64, 7, 42] {
        let sharp = sharp_scene(512, 342, seed);
        let cases: Vec<(&str, Gray, Vec<FaceBox>, bool)> = vec![
            ("nette", sharp.clone(), vec![], false),
            ("nette + bruit ISO", noisy(&sharp, 12, seed), vec![], false),
            ("flou gaussien σ=2", gaussian(&sharp, 2.0), vec![], true),
            ("flou gaussien σ=4", gaussian(&sharp, 4.0), vec![], true),
            ("bougé 9 px", motion(&sharp, 9), vec![], true),
            (
                "fond flou, sans visage",
                shallow_depth(&sharp),
                vec![],
                false,
            ),
            (
                "fond flou, visage net",
                shallow_depth(&sharp),
                vec![subject_face()],
                false,
            ),
            (
                "visage flou de bougé",
                motion(&sharp, 9),
                vec![subject_face()],
                true,
            ),
        ];
        for (name, img, faces, blurred) in cases {
            let result = quality::sharpness(&img, &faces);
            rows.push((
                format!(
                    "graine {seed:>2} · {name:<24} score {:>8.1} zone {:?}",
                    result.score, result.zone
                ),
                result,
                blurred,
                faces.is_empty(),
            ));
        }
    }
    println!(
        "{}",
        rows.iter()
            .map(|r| r.0.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    );
    for (line, result, blurred, no_face) in &rows {
        assert_eq!(
            result.score < threshold,
            *blurred,
            "{line} (seuil {threshold})"
        );
        if !no_face {
            assert_eq!(result.zone, Zone::Face);
        }
    }
}

#[test]
fn the_eyes_are_preferred_over_the_whole_face() {
    let img = sharp_scene(512, 342, 3);
    let face = FaceBox {
        x: 0.3,
        y: 0.2,
        w: 0.4,
        h: 0.5,
        left_eye: vec![(0.38, 0.35), (0.42, 0.33), (0.46, 0.35), (0.42, 0.37)],
        right_eye: vec![(0.54, 0.35), (0.58, 0.33), (0.62, 0.35), (0.58, 0.37)],
    };
    let result = quality::sharpness(&img, &[face]);
    assert_eq!(result.zone, Zone::Eyes);
    assert!(
        result.rect.w < 512 / 2,
        "la zone des yeux est plus petite que le visage"
    );
}

// ---------------------------------------------------------------------------------------
// P8 rafales, P9 exposition, P10 yeux fermés
// ---------------------------------------------------------------------------------------

use organizer_core::photo::quality::BurstCandidate;

/// Décale l'image de `dx` pixels (une rafale : le sujet bouge un peu entre deux vues).
fn shifted(img: &Gray, dx: usize) -> Gray {
    let (w, h) = (img.width, img.height);
    let pixels = (0..w * h)
        .map(|i| img.pixels[(i / w) * w + ((i % w) + dx).min(w - 1)])
        .collect();
    Gray {
        width: w,
        height: h,
        pixels,
    }
}

// Scenario: Rafale
#[test]
fn eight_close_photos_in_under_three_seconds_are_one_burst_and_the_sharpest_is_suggested() {
    let base = sharp_scene(512, 342, 9);
    let mut photos: Vec<BurstCandidate> = (0..8)
        .map(|i| BurstCandidate {
            id: format!("DSC{:04}.ARW", i + 1),
            taken: Some(1000.0 + f64::from(i) * 0.35),
            dhash: quality::dhash(&shifted(&base, i as usize * 2)),
            sharpness: [40.0, 55.0, 80.0, 120.0, 95.0, 30.0, 60.0, 70.0][i as usize],
            eyes_closed: false,
        })
        .collect();
    // Une autre photo, 10 s plus tard : ce n'est plus la même rafale.
    let other = sharp_scene(512, 342, 77);
    photos.push(BurstCandidate {
        id: "DSC0100.ARW".into(),
        taken: Some(1010.0),
        dhash: quality::dhash(&other),
        sharpness: 90.0,
        eyes_closed: false,
    });
    // Une photo prise juste après, mais d'une tout autre scène : pas dans la rafale non plus.
    photos.push(BurstCandidate {
        id: "DSC0101.ARW".into(),
        taken: Some(1010.4),
        dhash: quality::dhash(&sharp_scene(512, 342, 1234)),
        sharpness: 90.0,
        eyes_closed: false,
    });

    let bursts = quality::bursts(photos);
    assert_eq!(bursts.len(), 1, "{bursts:?}");
    assert_eq!(bursts[0].members.len(), 8);
    assert_eq!(bursts[0].best, "DSC0004.ARW", "la plus nette");
}

#[test]
fn in_a_burst_open_eyes_win_over_a_sharper_photo_with_closed_eyes() {
    let hash = quality::dhash(&sharp_scene(256, 171, 5));
    let photos = vec![
        BurstCandidate {
            id: "a".into(),
            taken: Some(0.0),
            dhash: hash,
            sharpness: 200.0,
            eyes_closed: true,
        },
        BurstCandidate {
            id: "b".into(),
            taken: Some(0.4),
            dhash: hash,
            sharpness: 90.0,
            eyes_closed: false,
        },
    ];
    assert_eq!(quality::bursts(photos)[0].best, "b");
}

#[test]
fn exif_times_keep_their_fraction_of_a_second() {
    let a = quality::exif_seconds("2026:10:11 15:02:11", Some("25")).unwrap_or_default();
    let b = quality::exif_seconds("2026:10:11 15:02:12", Some("05")).unwrap_or_default();
    assert!((b - a - 0.8).abs() < 1e-6);
    assert_eq!(
        quality::exif_seconds("1970:01:01 00:00:00", None),
        Some(0.0)
    );
    assert_eq!(quality::exif_seconds("pas une date", None), None);
}

#[test]
fn exposure_counts_clipped_highlights_and_blocked_shadows() {
    let (w, h) = (100, 100);
    // 3 % de blanc pur, 10 % de noir, le reste en gris moyen.
    let pixels: Vec<u8> = (0..w * h)
        .map(|i| {
            if i < 300 {
                255
            } else if i < 1300 {
                0
            } else {
                128
            }
        })
        .collect();
    let e = quality::exposure(&Gray {
        width: w,
        height: h,
        pixels,
    });
    assert!((e.clipped_high - 0.03).abs() < 1e-9);
    assert!((e.clipped_low - 0.10).abs() < 1e-9);
    assert!(
        e.clipped_high > quality::DEFAULT_HIGHLIGHT_LIMIT
            && e.clipped_low > quality::DEFAULT_SHADOW_LIMIT
    );
    assert_eq!(e.histogram.len(), 64);
    assert!((e.histogram.iter().sum::<f64>() - 1.0).abs() < 1e-9);
    // Une scène bien exposée (dégradé de 30 à 220) n'est pas signalée.
    let gradient: Vec<u8> = (0..w * h).map(|i| (30 + (i % w) * 190 / w) as u8).collect();
    let fine = quality::exposure(&Gray {
        width: w,
        height: h,
        pixels: gradient,
    });
    assert_eq!((fine.clipped_high, fine.clipped_low), (0.0, 0.0));
}

fn eye(cx: f64, cy: f64, half_w: f64, half_h: f64) -> Vec<(f64, f64)> {
    vec![
        (cx - half_w, cy),
        (cx, cy - half_h),
        (cx + half_w, cy),
        (cx, cy + half_h),
    ]
}

#[test]
fn closed_eyes_are_flagged_only_when_both_are_closed() {
    let (w, h) = (1024, 683);
    // Œil de 60 px de large : ouvert = 20 px de haut, fermé = 4 px.
    let (half_w, open, closed) = (30.0 / w as f64, 10.0 / h as f64, 2.0 / h as f64);
    let face = |left: f64, right: f64| FaceBox {
        x: 0.3,
        y: 0.2,
        w: 0.4,
        h: 0.5,
        left_eye: eye(0.42, 0.35, half_w, left),
        right_eye: eye(0.58, 0.35, half_w, right),
    };
    assert!(!quality::eyes_closed(&[face(open, open)], w, h));
    assert!(quality::eyes_closed(&[face(closed, closed)], w, h));
    assert!(
        !quality::eyes_closed(&[face(closed, open)], w, h),
        "un clin d'œil n'est pas « yeux fermés »"
    );
    // Visage trop petit pour juger : pas de suggestion.
    let tiny = FaceBox {
        left_eye: eye(0.5, 0.5, 2.0 / w as f64, 0.5 / h as f64),
        right_eye: eye(0.52, 0.5, 2.0 / w as f64, 0.5 / h as f64),
        ..FaceBox::default()
    };
    assert!(!quality::eyes_closed(&[tiny], w, h));
}

// ---------------------------------------------------------------------------------------
// P11 : XMP à côté des photos
// ---------------------------------------------------------------------------------------

#[path = "common/mod.rs"]
mod common;

use organizer_core::exec::{self, SidecarWrite};
use organizer_core::photo::xmp;

const LIGHTROOM_XMP: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:xmp="http://ns.adobe.com/xap/1.0/"
    xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
    xmp:Rating="2"
    crs:Exposure2012="+0.35"
    crs:WhiteBalance="As Shot"/>
 </rdf:RDF>
</x:xmpmeta>"#;

#[test]
fn a_new_xmp_carries_stars_label_and_reject() {
    let four = Mark::default()
        .apply(Action::Stars(4))
        .apply(Action::Label(Label::Red));
    let x = xmp::render(None, four);
    assert!(x.contains("xmp:Rating=\"4\"") && x.contains("xmp:Label=\"Red\""));
    assert_eq!(xmp::mark_of(&xmp::read(&x)), four);
    let rejected = xmp::render(None, Mark::default().apply(Action::Reject));
    assert!(
        rejected.contains("xmp:Rating=\"-1\""),
        "rejet = -1 (convention de Bridge)"
    );
    assert_eq!(xmp::mark_of(&xmp::read(&rejected)).choice, Choice::Reject);
}

#[test]
fn an_existing_lightroom_xmp_keeps_its_develop_settings() {
    let updated = xmp::render(
        Some(LIGHTROOM_XMP),
        Mark::default()
            .apply(Action::Stars(5))
            .apply(Action::Label(Label::Green)),
    );
    assert!(updated.contains("xmp:Rating=\"5\"") && updated.contains("xmp:Label=\"Green\""));
    assert!(
        updated.contains("crs:Exposure2012=\"+0.35\"")
            && updated.contains("crs:WhiteBalance=\"As Shot\"")
    );
    // Retirer l'étiquette ne touche qu'à elle.
    let no_label = xmp::render(Some(&updated), Mark::default().apply(Action::Stars(5)));
    assert!(!no_label.contains("xmp:Label") && no_label.contains("crs:Exposure2012"));
    // La forme « élément » est lue aussi, et une étiquette française est comprise.
    let element =
        "<rdf:Description><xmp:Rating>3</xmp:Rating><xmp:Label>Rouge</xmp:Label></rdf:Description>";
    let mark = xmp::mark_of(&xmp::read(element));
    assert_eq!((mark.stars, mark.label), (3, Some(Label::Red)));
}

// Scenario: Les RAW ne sont jamais modifiés
#[test]
fn four_stars_go_into_the_xmp_and_the_raw_is_untouched_and_it_can_be_undone() -> TestResult {
    let home = visible_tempdir()?;
    let raw = home.path().join("DSC0002.ARW");
    std::fs::write(&raw, b"donnees du capteur")?;
    let lr = home.path().join("DSC0003.ARW");
    std::fs::write(&lr, b"autre")?;
    std::fs::write(xmp::sidecar(&lr), LIGHTROOM_XMP)?;
    let before = organizer_core::exec::file_hash(&raw)?;
    let journal = home.path().join("xmp-journal.jsonl");
    let rules = rules_for(home.path())?;
    let four = Mark::default().apply(Action::Stars(4));
    let writes = vec![
        SidecarWrite {
            path: xmp::sidecar(&raw),
            previous: None,
            content: xmp::render(None, four),
        },
        SidecarWrite {
            path: xmp::sidecar(&lr),
            previous: Some(LIGHTROOM_XMP.into()),
            content: xmp::render(Some(LIGHTROOM_XMP), four),
        },
    ];
    let report = exec::write_sidecars(&writes, &journal, &rules)?;
    assert_eq!((report.created, report.updated), (1, 1));
    assert_eq!(xmp::sidecar(&raw), home.path().join("DSC0002.xmp"));
    assert_eq!(
        xmp::read(&std::fs::read_to_string(home.path().join("DSC0002.xmp"))?).rating,
        Some(4)
    );
    assert_eq!(
        organizer_core::exec::file_hash(&raw)?,
        before,
        "le RAW n'est jamais modifié"
    );

    // Annuler : l'XMP de Lightroom reprend son contenu, le nouveau part à la corbeille.
    let trash_dir = visible_tempdir()?;
    let trash = common::DirTrash::new(trash_dir.path());
    assert_eq!(exec::undo_sidecars(&journal, &trash)?, 2);
    assert_eq!(std::fs::read_to_string(xmp::sidecar(&lr))?, LIGHTROOM_XMP);
    assert!(!home.path().join("DSC0002.xmp").exists());
    assert_eq!(trash.len()?, 1, "jamais supprimé : à la corbeille");
    assert_eq!(
        exec::undo_sidecars(&journal, &trash)?,
        0,
        "rien à annuler deux fois"
    );
    Ok(())
}

#[test]
fn an_xmp_changed_since_the_preview_is_left_alone_and_only_xmp_files_are_written() -> TestResult {
    let home = visible_tempdir()?;
    let lr = home.path().join("DSC0004.ARW");
    std::fs::write(xmp::sidecar(&lr), "<rdf:Description xmp:Rating=\"1\"/>")?;
    let rules = rules_for(home.path())?;
    let journal = home.path().join("xmp-journal.jsonl");
    let stale = SidecarWrite {
        path: xmp::sidecar(&lr),
        previous: Some(LIGHTROOM_XMP.into()),
        content: "x".into(),
    };
    let report = exec::write_sidecars(&[stale], &journal, &rules)?;
    assert_eq!(report.skipped.len(), 1);
    assert_eq!(
        std::fs::read_to_string(xmp::sidecar(&lr))?,
        "<rdf:Description xmp:Rating=\"1\"/>"
    );
    let raw_write = SidecarWrite {
        path: lr.clone(),
        previous: None,
        content: "x".into(),
    };
    assert!(
        exec::write_sidecars(&[raw_write], &journal, &rules).is_err(),
        "jamais autre chose qu'un .xmp"
    );
    Ok(())
}

// ---------------------------------------------------------------------------------------
// P12 : vidéos
// ---------------------------------------------------------------------------------------

#[test]
fn very_short_clips_are_suggested_as_accidental() {
    assert!(quality::short_clip(
        Some(0.8),
        quality::DEFAULT_SHORT_CLIP_SECS
    ));
    assert!(!quality::short_clip(
        Some(26.7),
        quality::DEFAULT_SHORT_CLIP_SECS
    ));
    assert!(
        !quality::short_clip(None, quality::DEFAULT_SHORT_CLIP_SECS),
        "durée inconnue : pas de suggestion"
    );
}

#[test]
fn identical_videos_are_found_without_reading_the_others() -> TestResult {
    let dir = visible_tempdir()?;
    let (a, b, c) = (
        dir.path().join("C0001.MP4"),
        dir.path().join("C0001 (2).MP4"),
        dir.path().join("C0002.MP4"),
    );
    std::fs::write(&a, b"meme video")?;
    std::fs::write(&b, b"meme video")?;
    std::fs::write(&c, b"autre video, autre taille")?;
    let files: Vec<(PathBuf, u64)> = [&a, &b, &c]
        .iter()
        .map(|p| ((*p).clone(), std::fs::metadata(p).map_or(0, |m| m.len())))
        .collect();
    let groups = quality::identical_groups(&files);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].len(), 2);
    Ok(())
}

// ---------------------------------------------------------------------------------------
// P13 : séances, lot de suggestions annulable
// ---------------------------------------------------------------------------------------

#[test]
fn more_than_two_hours_without_a_photo_starts_a_new_session() {
    let h = 3600;
    // Matin (3 photos), après-midi 5 h plus tard (2 photos), soir 3 h plus tard (1 photo).
    let times = [9 * h, 9 * h + 60, 10 * h, 15 * h, 15 * h + 30, 18 * h + 5];
    let groups = cull::sessions(&times, cull::DEFAULT_SESSION_GAP_SECS);
    assert_eq!(groups, vec![vec![0, 1, 2], vec![3, 4], vec![5]]);
    // Un écart réglé à 6 h réunit le matin et l'après-midi.
    assert_eq!(cull::sessions(&times, 6 * h).len(), 1);
}

// Scenario: Accepter les suggestions en un lot annulable
#[test]
fn twelve_suggested_rejects_are_accepted_in_one_batch_and_undone_back_to_their_state() {
    let photos: Vec<Vec<PathBuf>> = (1..=12)
        .map(|i| vec![PathBuf::from(format!("/s/DSC{i:04}.ARW"))])
        .collect();
    let mut marks = Marks::default();
    // Une photo déjà gardée et une déjà notée 3 étoiles : le lot ne doit pas les écraser.
    marks.apply(&photos[0], Action::Keep);
    marks.apply(&photos[1], Action::Stars(3));
    let original = marks.clone();

    let (before, changed) = cull::accept_rejects(&mut marks, &photos);
    assert_eq!(changed, 11, "la photo gardée n'est pas rejetée");
    assert_eq!(marks.get(&photos[0][0]).choice, Choice::Keep);
    assert_eq!(
        marks.get(&photos[1][0]),
        Mark {
            choice: Choice::Reject,
            stars: 3,
            label: None
        }
    );
    assert!(
        photos[2..]
            .iter()
            .all(|p| marks.get(&p[0]).choice == Choice::Reject)
    );

    // Annuler le lot : tout revient comme avant.
    marks = before;
    assert_eq!(marks, original);
}

// ---------------------------------------------------------------------------------------
// P14 : export de la sélection, GPS retiré des copies JPEG
// ---------------------------------------------------------------------------------------

use organizer_core::photo::export::{self, Selection};
use organizer_core::photo::gps;

/// Petit JPEG avec un bloc EXIF (petit-boutiste) dont le dossier GPS contient une latitude.
fn jpeg_with_gps() -> Vec<u8> {
    let mut tiff: Vec<u8> = Vec::new();
    tiff.extend_from_slice(b"II");
    tiff.extend_from_slice(&42u16.to_le_bytes());
    tiff.extend_from_slice(&8u32.to_le_bytes()); // IFD0 à 8
    // IFD0 : une entrée, 0x8825 (GPSInfo) → dossier GPS à 26.
    tiff.extend_from_slice(&1u16.to_le_bytes());
    tiff.extend_from_slice(&0x8825u16.to_le_bytes());
    tiff.extend_from_slice(&4u16.to_le_bytes());
    tiff.extend_from_slice(&1u32.to_le_bytes());
    tiff.extend_from_slice(&26u32.to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes()); // pas d'IFD suivant
    // Dossier GPS à 26 : LatitudeRef "N" (ASCII, 2, en place), Latitude (3 rationnels à 56).
    tiff.extend_from_slice(&2u16.to_le_bytes());
    tiff.extend_from_slice(&1u16.to_le_bytes());
    tiff.extend_from_slice(&2u16.to_le_bytes());
    tiff.extend_from_slice(&2u32.to_le_bytes());
    tiff.extend_from_slice(b"N\0\0\0");
    tiff.extend_from_slice(&2u16.to_le_bytes());
    tiff.extend_from_slice(&5u16.to_le_bytes());
    tiff.extend_from_slice(&3u32.to_le_bytes());
    tiff.extend_from_slice(&56u32.to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes());
    assert_eq!(tiff.len(), 56);
    for value in [48u32, 1, 51, 1, 2470, 100] {
        tiff.extend_from_slice(&value.to_le_bytes()); // 48° 51' 24,70"
    }
    let mut app1 = b"Exif\0\0".to_vec();
    app1.extend_from_slice(&tiff);
    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1];
    jpeg.extend_from_slice(&((app1.len() + 2) as u16).to_be_bytes());
    jpeg.extend_from_slice(&app1);
    jpeg.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x02, 0x11, 0x22, 0xFF, 0xD9]);
    jpeg
}

#[test]
fn the_gps_position_is_removed_from_a_jpeg_copy_and_nothing_else_moves() -> TestResult {
    let original = jpeg_with_gps();
    let latitude: Vec<u8> = 2470u32.to_le_bytes().to_vec();
    assert!(contains(&original, &latitude));
    let (stripped, had) = gps::strip_gps_jpeg(&original)?;
    assert!(had);
    assert_eq!(stripped.len(), original.len(), "la structure ne bouge pas");
    assert!(
        !contains(&stripped, &latitude),
        "la latitude n'est plus dans la copie"
    );
    assert!(!contains(&stripped, b"N\0\0\0"));
    assert!(
        stripped.ends_with(&[0xFF, 0xDA, 0x00, 0x02, 0x11, 0x22, 0xFF, 0xD9]),
        "l'image est intacte"
    );
    // Une photo sans GPS reste identique.
    let plain = vec![0xFF, 0xD8, 0xFF, 0xDA, 0x00, 0x02, 0xFF, 0xD9];
    assert_eq!(gps::strip_gps_jpeg(&plain)?, (plain.clone(), false));
    assert!(gps::strip_gps_jpeg(b"pas un jpeg").is_err());
    Ok(())
}

#[test]
fn exporting_kept_photos_copies_them_without_touching_the_originals() -> TestResult {
    let home = visible_tempdir()?;
    let session = home.path().join("Séance");
    std::fs::create_dir_all(session.join("RAW"))?;
    std::fs::create_dir_all(session.join("JPEG"))?;
    std::fs::write(session.join("RAW").join("DSC0001.ARW"), b"raw 1")?;
    std::fs::write(session.join("JPEG").join("DSC0001.JPG"), jpeg_with_gps())?;
    std::fs::write(session.join("RAW").join("DSC0002.ARW"), b"raw 2")?;
    let before = snapshot(&session);
    let shots = cull::shots(import::list_media(&session));
    let mut marks = Marks::default();
    let keep = shots.iter().find(|s| s.members.len() == 2).ok_or("paire")?;
    marks.apply(&keep.members, Action::Keep);
    let files = export::select(&shots, |p| marks.get(p), Selection::Kept);
    assert_eq!(files.len(), 2, "le RAW et son JPEG");
    assert!(export::select(&shots, |p| marks.get(p), Selection::MinStars(3)).is_empty());

    let delivery = home.path().join("Livraison");
    let report = export::run(&files, &delivery, true, &rules_for(home.path())?);
    assert_eq!(
        (report.copied, report.gps_removed, report.errors.len()),
        (2, 1, 0)
    );
    assert_eq!(
        report.gps_kept.len(),
        1,
        "le RAW est copié tel quel : signalé"
    );
    let copy = std::fs::read(delivery.join("DSC0001.JPG"))?;
    assert!(!contains(&copy, &2470u32.to_le_bytes()));
    assert_eq!(snapshot(&session), before, "les originaux n'ont pas bougé");
    // Exporter une seconde fois ne remplace rien : un nom libre est pris pour la copie modifiée.
    let again = export::run(&files, &delivery, true, &rules_for(home.path())?);
    assert_eq!(again.copied, 2);
    assert!(delivery.join("DSC0001 (2).JPG").exists());
    Ok(())
}

// ---------------------------------------------------------------------------------------
// P15 : vérification des sauvegardes
// ---------------------------------------------------------------------------------------

use organizer_core::cloud::NoCloud;
use organizer_core::photo::backup;

fn session_files(root: &Path) -> Vec<(PathBuf, u64)> {
    import::list_media(root)
        .into_iter()
        .map(|f| (f.path, f.size))
        .collect()
}

// Scenario: Séance non sauvegardée
#[test]
fn a_session_present_only_on_the_internal_disk_is_flagged_single_copy() -> TestResult {
    let home = visible_tempdir()?;
    let session = home.path().join("2026-10-11 Mariage");
    std::fs::create_dir_all(&session)?;
    std::fs::write(session.join("DSC0001.ARW"), b"raw 1")?;
    std::fs::write(session.join("DSC0002.ARW"), b"raw 2")?;
    let empty_backup = home.path().join("Disque externe");
    std::fs::create_dir_all(&empty_backup)?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let report = backup::check(
        &session_files(&session),
        &[empty_backup],
        &rules_for(home.path())?,
        &NoCloud,
        deadline,
    );
    assert!(report.single_copy());
    assert_eq!(
        (report.total, report.backed_up, report.only_here.len()),
        (2, 0, 2)
    );
    assert!(report.complete);
    Ok(())
}

#[test]
fn identical_copies_count_as_backups_even_renamed_but_not_a_same_size_impostor() -> TestResult {
    let home = visible_tempdir()?;
    let session = home.path().join("Séance");
    std::fs::create_dir_all(&session)?;
    std::fs::write(session.join("DSC0001.ARW"), b"raw 1")?;
    std::fs::write(session.join("DSC0002.ARW"), b"raw 2")?;
    std::fs::write(session.join("DSC0003.ARW"), b"raw 3")?;
    let nas = home.path().join("NAS");
    std::fs::create_dir_all(nas.join("2026"))?;
    std::fs::write(nas.join("2026").join("DSC0001.ARW"), b"raw 1")?;
    std::fs::write(nas.join("renommee.arw"), b"raw 2")?;
    std::fs::write(nas.join("DSC0003.ARW"), b"raw X")?; // même taille, autre contenu
    let before = snapshot(&nas);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let report = backup::check(
        &session_files(&session),
        std::slice::from_ref(&nas),
        &rules_for(home.path())?,
        &NoCloud,
        deadline,
    );
    assert_eq!((report.backed_up, report.only_here.len()), (2, 1));
    assert!(report.only_here[0].ends_with("DSC0003.ARW"));
    assert!(!report.single_copy());
    assert_eq!(snapshot(&nas), before, "les sauvegardes ne sont que lues");
    Ok(())
}
