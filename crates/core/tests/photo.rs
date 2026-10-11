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
