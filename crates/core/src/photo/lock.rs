//! Verrou de l'Espace Photographe (SPEC-photo §2.1, PLAN §10.1).
//!
//! - Une **clé de données** aléatoire (32 octets) chiffre tout ce que l'espace crée.
//! - Le mot de passe passe par **argon2id** (sel aléatoire) ; il en sort une clé qui chiffre
//!   la clé de données (XChaCha20-Poly1305). Sur le disque (`verrou.json`) : le sel, les
//!   paramètres et la clé de données **chiffrée**. Jamais le mot de passe, jamais une clé en clair.
//! - Vérifier le mot de passe = réussir à déchiffrer la clé de données.
//! - Après [`FREE_ATTEMPTS`] échecs, un délai qui double à chaque échec (plafonné). Le
//!   compteur (`essais.json`) est en clair : il freine la personne devant l'écran, pas une
//!   copie du fichier (contre ça : argon2id et les 12 caractères, THREATS P3).
//! - Réinitialiser détruit la clé chiffrée : tout le coffre devient illisible, puis ses
//!   fichiers sont vidés. Les photos, elles, ne sont jamais touchées.

use std::path::{Path, PathBuf};

use argon2::{Algorithm, Argon2, Params, Version};
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;
use zeroize::Zeroizing;

use super::vault;

/// Longueur minimale du mot de passe, en caractères.
pub const MIN_PASSWORD_CHARS: usize = 12;
/// Essais ratés permis avant le premier délai.
pub const FREE_ATTEMPTS: u32 = 3;
/// Délai maximal entre deux essais, en secondes.
pub const MAX_WAIT_SECS: u64 = 300;

/// Paramètres d'argon2id (mémoire en Kio, passes, fils).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KdfParams {
    pub m_kib: u32,
    pub t: u32,
    pub p: u32,
}

impl KdfParams {
    /// Réglage de l'app : 256 Mio, 5 passes, 1 fil. Mesuré sur un MacBook Pro M4 (build
    /// release, 2026-10-11) : environ 0,47 s par essai (64 Mio et 3 passes : 0,06 s seulement).
    pub const APP: Self = Self {
        m_kib: 256 * 1024,
        t: 5,
        p: 1,
    };
}

/// La clé de données, en mémoire seulement ; effacée quand elle est libérée.
pub struct DataKey(Zeroizing<[u8; 32]>);

impl DataKey {
    pub(crate) fn bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl std::fmt::Debug for DataKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DataKey(…)")
    }
}

/// Erreur du verrou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockError {
    TooShort { min: usize },
    AlreadyCreated,
    NotCreated,
    WrongPassword,
    TooSoon { wait_secs: u64 },
    Damaged(String),
    Io(String),
}

impl std::fmt::Display for LockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooShort { min } => {
                write!(f, "Le mot de passe doit faire au moins {min} caractères.")
            }
            Self::AlreadyCreated => f.write_str("Un mot de passe existe déjà pour cet espace."),
            Self::NotCreated => f.write_str("Aucun mot de passe n'a encore été créé."),
            Self::WrongPassword => f.write_str("Mot de passe incorrect."),
            Self::TooSoon { wait_secs } => {
                write!(f, "Trop d'essais ratés : réessaie dans {wait_secs} s.")
            }
            Self::Damaged(why) => write!(f, "Verrou illisible ({why}) : réinitialise l'espace."),
            Self::Io(why) => write!(f, "Accès au disque impossible : {why}"),
        }
    }
}

impl std::error::Error for LockError {}

fn io(error: std::io::Error) -> LockError {
    LockError::Io(error.to_string())
}

#[derive(Serialize, Deserialize)]
struct LockFile {
    format: u32,
    kdf: KdfParams,
    salt: String,
    /// Clé de données chiffrée (nonce + texte chiffré + étiquette), en hexadécimal.
    key: String,
}

#[derive(Default, Serialize, Deserialize)]
struct Attempts {
    failures: u32,
    last: u64,
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

pub(crate) fn random<const N: usize>() -> Result<[u8; N], LockError> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|e| LockError::Io(format!("aléa indisponible : {e}")))?;
    Ok(bytes)
}

fn derive(
    password: &str,
    salt: &[u8],
    params: KdfParams,
) -> Result<Zeroizing<[u8; 32]>, LockError> {
    // Même mot de passe, même clé, quelle que soit la façon dont les accents ont été saisis.
    let password = Zeroizing::new(password.nfc().collect::<String>());
    let params = Params::new(params.m_kib, params.t, params.p, Some(32))
        .map_err(|e| LockError::Damaged(e.to_string()))?;
    let mut out = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(password.as_bytes(), salt, out.as_mut())
        .map_err(|e| LockError::Damaged(e.to_string()))?;
    Ok(out)
}

/// Le verrou d'un espace, rangé dans `dir` (le dossier `photo` des données de l'app).
pub struct Lock {
    dir: PathBuf,
}

impl Lock {
    pub fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
        }
    }

    fn lock_path(&self) -> PathBuf {
        self.dir.join("verrou.json")
    }

    fn attempts_path(&self) -> PathBuf {
        self.dir.join("essais.json")
    }

    /// Dossier du coffre chiffré.
    pub fn vault_dir(&self) -> PathBuf {
        self.dir.join("coffre")
    }

    fn read_lock(&self) -> Option<LockFile> {
        let text = std::fs::read_to_string(self.lock_path()).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// Vrai si un mot de passe a été créé (et pas réinitialisé).
    pub fn has_password(&self) -> bool {
        self.read_lock().is_some()
    }

    fn attempts(&self) -> Attempts {
        std::fs::read_to_string(self.attempts_path())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    fn save_attempts(&self, attempts: &Attempts) -> Result<(), LockError> {
        let text = if attempts.failures == 0 {
            String::new()
        } else {
            serde_json::to_string(attempts).map_err(|e| LockError::Io(e.to_string()))?
        };
        std::fs::write(self.attempts_path(), text).map_err(io)
    }

    /// Essais ratés depuis le dernier déverrouillage réussi.
    pub fn failures(&self) -> u32 {
        self.attempts().failures
    }

    /// Secondes à attendre avant le prochain essai (0 : maintenant).
    pub fn wait_secs(&self, now: u64) -> u64 {
        let attempts = self.attempts();
        if attempts.failures < FREE_ATTEMPTS {
            return 0;
        }
        let exponent = (attempts.failures - FREE_ATTEMPTS).min(16);
        let delay = (1u64 << exponent).min(MAX_WAIT_SECS);
        (attempts.last + delay).saturating_sub(now)
    }

    /// Crée le mot de passe : nouvelle clé de données, chiffrée par la clé tirée du mot de
    /// passe. Renvoie la clé de données (l'espace est déverrouillé).
    pub fn create(&self, password: &str, params: KdfParams) -> Result<DataKey, LockError> {
        if password.chars().count() < MIN_PASSWORD_CHARS {
            return Err(LockError::TooShort {
                min: MIN_PASSWORD_CHARS,
            });
        }
        if self.has_password() {
            return Err(LockError::AlreadyCreated);
        }
        let salt = random::<16>()?;
        let data_key = DataKey(Zeroizing::new(random::<32>()?));
        let password_key = derive(password, &salt, params)?;
        let wrapped = vault::seal(&password_key, data_key.bytes())?;
        let file = LockFile {
            format: 1,
            kdf: params,
            salt: hex(&salt),
            key: hex(&wrapped),
        };
        std::fs::create_dir_all(&self.dir).map_err(io)?;
        let text = serde_json::to_string_pretty(&file).map_err(|e| LockError::Io(e.to_string()))?;
        std::fs::write(self.lock_path(), text).map_err(io)?;
        self.save_attempts(&Attempts::default())?;
        Ok(data_key)
    }

    /// Déverrouille avec le mot de passe. Un essai trop tôt est refusé **sans** calcul ;
    /// un échec est compté, une réussite remet le compteur à zéro.
    pub fn unlock(&self, password: &str, now: u64) -> Result<DataKey, LockError> {
        let file = self.read_lock().ok_or(LockError::NotCreated)?;
        let wait_secs = self.wait_secs(now);
        if wait_secs > 0 {
            return Err(LockError::TooSoon { wait_secs });
        }
        let salt = unhex(&file.salt).ok_or_else(|| LockError::Damaged("sel".into()))?;
        let wrapped = unhex(&file.key).ok_or_else(|| LockError::Damaged("clé".into()))?;
        let password_key = derive(password, &salt, file.kdf)?;
        match vault::open(&password_key, &wrapped) {
            Ok(plain) if plain.len() == 32 => {
                let mut key = Zeroizing::new([0u8; 32]);
                key.copy_from_slice(&plain);
                self.save_attempts(&Attempts::default())?;
                Ok(DataKey(key))
            }
            _ => {
                let mut attempts = self.attempts();
                attempts.failures = attempts.failures.saturating_add(1);
                attempts.last = now;
                self.save_attempts(&attempts)?;
                Err(LockError::WrongPassword)
            }
        }
    }

    /// Réinitialise l'espace (mot de passe oublié) : la clé chiffrée est détruite, ce qui
    /// rend tout le coffre illisible, puis chaque fichier du coffre est vidé. Rien n'est
    /// supprimé (THREATS F7) et aucune photo n'est touchée : seul le dossier de l'espace l'est.
    pub fn reset(&self) -> Result<(), LockError> {
        for path in [self.lock_path(), self.attempts_path()] {
            if path.exists() {
                std::fs::write(&path, "").map_err(io)?;
            }
        }
        let vault = self.vault_dir();
        if vault.is_dir() {
            for entry in walkdir::WalkDir::new(&vault).follow_links(false) {
                let entry = entry.map_err(|e| LockError::Io(e.to_string()))?;
                if entry.file_type().is_file() {
                    std::fs::OpenOptions::new()
                        .write(true)
                        .truncate(true)
                        .open(entry.path())
                        .map_err(io)?;
                }
            }
        }
        Ok(())
    }
}
