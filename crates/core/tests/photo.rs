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
