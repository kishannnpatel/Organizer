//! Clé d'API Claude de l'utilisateur (THREATS D1) : dans le Trousseau macOS ou le
//! Gestionnaire d'identification Windows. Sous Linux (pas de trousseau standard garanti),
//! un fichier lisible par l'utilisateur seul. Une ancienne clé en fichier est déplacée dans
//! le trousseau puis effacée du fichier.

use std::io::Write;
use std::path::{Path, PathBuf};

/// Où une clé peut être rangée.
pub trait SecretBackend {
    fn get(&self) -> Result<Option<String>, String>;
    fn set(&self, secret: &str) -> Result<(), String>;
    fn delete(&self) -> Result<(), String>;
    /// Nom affiché à l'utilisateur (« Trousseau macOS »…).
    fn label(&self) -> &'static str;
}

/// Fichier `0600` : lisible et modifiable par l'utilisateur seul. Vidé, jamais supprimé.
pub struct FileBackend(pub PathBuf);

fn write_private(path: &Path, text: &str) -> Result<(), String> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        options.mode(0o600);
        let mut file = options.open(path).map_err(|e| e.to_string())?;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
        file.write_all(text.as_bytes()).map_err(|e| e.to_string())
    }
    #[cfg(not(unix))]
    {
        let mut file = options.open(path).map_err(|e| e.to_string())?;
        file.write_all(text.as_bytes()).map_err(|e| e.to_string())
    }
}

impl SecretBackend for FileBackend {
    fn get(&self) -> Result<Option<String>, String> {
        match std::fs::read_to_string(&self.0) {
            Ok(text) => Ok(Some(text.trim().to_owned()).filter(|k| !k.is_empty())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }
    fn set(&self, secret: &str) -> Result<(), String> {
        write_private(&self.0, secret)
    }
    fn delete(&self) -> Result<(), String> {
        if self.0.exists() {
            write_private(&self.0, "")?;
        }
        Ok(())
    }
    fn label(&self) -> &'static str {
        "fichier privé"
    }
}

/// Trousseau du système (macOS, Windows).
#[cfg(any(target_os = "macos", windows))]
pub struct SystemKeychain {
    entry: keyring::Entry,
}

#[cfg(any(target_os = "macos", windows))]
impl SystemKeychain {
    /// Entrée « fr.kishanpatel.organizer » / « claude-api-key ».
    pub fn new() -> Result<Self, String> {
        keyring::Entry::new("fr.kishanpatel.organizer", "claude-api-key")
            .map(|entry| Self { entry })
            .map_err(|e| format!("trousseau indisponible : {e}"))
    }
}

#[cfg(any(target_os = "macos", windows))]
impl SecretBackend for SystemKeychain {
    fn get(&self) -> Result<Option<String>, String> {
        match self.entry.get_password() {
            Ok(secret) => Ok(Some(secret).filter(|k| !k.trim().is_empty())),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(format!("trousseau illisible : {error}")),
        }
    }
    fn set(&self, secret: &str) -> Result<(), String> {
        self.entry
            .set_password(secret)
            .map_err(|e| format!("trousseau : {e}"))
    }
    fn delete(&self) -> Result<(), String> {
        match self.entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(format!("trousseau : {error}")),
        }
    }
    fn label(&self) -> &'static str {
        if cfg!(target_os = "macos") {
            "Trousseau macOS"
        } else {
            "Gestionnaire d'identification Windows"
        }
    }
}

/// La clé, rangée au mieux sur ce système, avec reprise d'une ancienne clé en fichier.
pub struct KeyStore {
    main: Box<dyn SecretBackend + Send + Sync>,
    legacy: FileBackend,
}

impl KeyStore {
    /// Trousseau du système si possible ; sinon (Linux) le fichier `legacy_file`.
    pub fn for_this_system(legacy_file: PathBuf) -> Self {
        #[cfg(any(target_os = "macos", windows))]
        if let Ok(keychain) = SystemKeychain::new() {
            return Self::with_backend(Box::new(keychain), legacy_file);
        }
        Self::with_backend(Box::new(FileBackend(legacy_file.clone())), legacy_file)
    }

    /// Magasin explicite (tests).
    pub fn with_backend(main: Box<dyn SecretBackend + Send + Sync>, legacy_file: PathBuf) -> Self {
        Self {
            main,
            legacy: FileBackend(legacy_file),
        }
    }

    fn same_place(&self) -> bool {
        self.main.label() == self.legacy.label()
    }

    /// La clé enregistrée. Une ancienne clé en fichier passe dans le trousseau, puis le
    /// fichier est vidé.
    pub fn load(&self) -> Result<Option<String>, String> {
        if let Some(key) = self.main.get()? {
            return Ok(Some(key));
        }
        if self.same_place() {
            return Ok(None);
        }
        match self.legacy.get()? {
            Some(old) => {
                self.main.set(&old)?;
                self.legacy.delete()?;
                Ok(Some(old))
            }
            None => Ok(None),
        }
    }

    /// Enregistre une nouvelle clé (et efface toute copie en fichier).
    pub fn save(&self, key: &str) -> Result<(), String> {
        self.main.set(key)?;
        if !self.same_place() {
            self.legacy.delete()?;
        }
        Ok(())
    }

    /// Oublie la clé partout : l'ancien fichier est vidé même si le trousseau refuse.
    pub fn forget(&self) -> Result<(), String> {
        let main = self.main.delete();
        let legacy = self.legacy.delete();
        main.and(legacy)
    }

    /// Où la clé est rangée, pour le dire à l'utilisateur.
    pub fn location(&self) -> &'static str {
        self.main.label()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Faux trousseau en mémoire : aucun test ne touche le vrai trousseau de l'utilisateur.
    #[derive(Default)]
    struct Memory(Mutex<Option<String>>);

    impl SecretBackend for Memory {
        fn get(&self) -> Result<Option<String>, String> {
            Ok(self.0.lock().map_err(|e| e.to_string())?.clone())
        }
        fn set(&self, secret: &str) -> Result<(), String> {
            *self.0.lock().map_err(|e| e.to_string())? = Some(secret.to_owned());
            Ok(())
        }
        fn delete(&self) -> Result<(), String> {
            *self.0.lock().map_err(|e| e.to_string())? = None;
            Ok(())
        }
        fn label(&self) -> &'static str {
            "mémoire"
        }
    }

    #[test]
    fn an_old_key_file_moves_into_the_keychain_and_is_emptied()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let file = dir.path().join("claude-key");
        std::fs::write(&file, "sk-ant-ancienne-cle-000000000000")?;
        let store = KeyStore::with_backend(Box::new(Memory::default()), file.clone());

        assert_eq!(
            store.load()?.as_deref(),
            Some("sk-ant-ancienne-cle-000000000000")
        );
        assert_eq!(std::fs::read_to_string(&file)?, "");
        assert_eq!(
            store.load()?.as_deref(),
            Some("sk-ant-ancienne-cle-000000000000")
        );

        store.forget()?;
        assert_eq!(store.load()?, None);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn without_keychain_the_file_is_private() -> Result<(), Box<dyn std::error::Error>> {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::Builder::new()
            .prefix("organizer-test-")
            .tempdir()?;
        let file = dir.path().join("claude-key");
        let store = KeyStore::with_backend(Box::new(FileBackend(file.clone())), file.clone());
        store.save("sk-ant-cle-de-test-000000000000")?;
        assert_eq!(
            std::fs::metadata(&file)?.permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            store.load()?.as_deref(),
            Some("sk-ant-cle-de-test-000000000000")
        );
        Ok(())
    }
}
