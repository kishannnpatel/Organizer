//! Coffre chiffré de l'Espace Photographe : tout ce que l'espace écrit sur le disque
//! (réglages, puis miniatures, aperçus, scores, séances) passe par ici, chiffré avec la clé
//! de données (XChaCha20-Poly1305, nonce aléatoire de 24 octets en tête de chaque fichier).

use std::path::{Path, PathBuf};

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};

use super::lock::{DataKey, LockError, random};

const NONCE: usize = 24;

/// Chiffre `plain` avec `key` : nonce aléatoire + texte chiffré + étiquette d'authenticité.
pub(crate) fn seal(key: &[u8; 32], plain: &[u8]) -> Result<Vec<u8>, LockError> {
    let cipher = XChaCha20Poly1305::new_from_slice(key)
        .map_err(|_| LockError::Damaged("taille de clé".into()))?;
    let nonce_bytes = random::<NONCE>()?;
    let nonce = XNonce::from(nonce_bytes);
    let sealed = cipher
        .encrypt(&nonce, plain)
        .map_err(|_| LockError::Damaged("chiffrement".into()))?;
    let mut out = Vec::with_capacity(NONCE + sealed.len());
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&sealed);
    Ok(out)
}

/// Déchiffre ce que [`seal`] a produit ; échoue si la clé est fausse ou le contenu modifié.
pub(crate) fn open(key: &[u8; 32], blob: &[u8]) -> Result<Vec<u8>, LockError> {
    if blob.len() < NONCE {
        return Err(LockError::Damaged("contenu trop court".into()));
    }
    let cipher = XChaCha20Poly1305::new_from_slice(key)
        .map_err(|_| LockError::Damaged("taille de clé".into()))?;
    let (nonce_bytes, sealed) = blob.split_at(NONCE);
    let mut nonce = [0u8; NONCE];
    nonce.copy_from_slice(nonce_bytes);
    cipher
        .decrypt(&XNonce::from(nonce), sealed)
        .map_err(|_| LockError::WrongPassword)
}

/// Le coffre ouvert avec une clé de données.
pub struct Vault<'a> {
    dir: PathBuf,
    key: &'a DataKey,
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

impl<'a> Vault<'a> {
    pub fn new(dir: &Path, key: &'a DataKey) -> Self {
        Self {
            dir: dir.to_path_buf(),
            key,
        }
    }

    fn path(&self, name: &str) -> Result<PathBuf, LockError> {
        if valid_name(name) {
            Ok(self.dir.join(name))
        } else {
            Err(LockError::Damaged(format!(
                "nom refusé dans le coffre : {name}"
            )))
        }
    }

    /// Écrit `plain` chiffré sous `name` (lettres minuscules, chiffres, `-` et `_`).
    pub fn write(&self, name: &str, plain: &[u8]) -> Result<(), LockError> {
        let path = self.path(name)?;
        std::fs::create_dir_all(&self.dir).map_err(|e| LockError::Io(e.to_string()))?;
        let sealed = seal(self.key.bytes(), plain)?;
        std::fs::write(path, sealed).map_err(|e| LockError::Io(e.to_string()))
    }

    /// Nom de fichier du coffre pour un élément (`id` : chemin, taille, date…) : une
    /// empreinte BLAKE3 **avec clé**, dérivée de la clé de données. Le même élément a toujours
    /// le même nom, mais le nom ne révèle rien (ni le chemin ni le nom de la photo).
    pub fn name_for(&self, prefix: &str, id: &str) -> String {
        let key = blake3::derive_key(
            "organizer espace photographe noms du coffre v1",
            self.key.bytes(),
        );
        let hash = blake3::keyed_hash(&key, id.as_bytes());
        format!("{prefix}-{}", &hash.to_hex()[..40])
    }

    /// Lit et déchiffre `name` ; `None` s'il n'existe pas, s'il a été vidé (réinitialisation)
    /// ou s'il ne se déchiffre pas avec cette clé.
    pub fn read(&self, name: &str) -> Option<Vec<u8>> {
        let blob = std::fs::read(self.path(name).ok()?).ok()?;
        open(self.key.bytes(), &blob).ok()
    }
}
