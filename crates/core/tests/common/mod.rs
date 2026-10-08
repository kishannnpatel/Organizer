//! Corbeille de test : un vrai dossier temporaire, qui se comporte comme la corbeille du
//! système (rien n'est supprimé, restauration sans écraser). La vraie corbeille de chaque OS
//! est testée dans `organizer-os`.

// Module partagé par plusieurs fichiers de test : chacun n'en utilise qu'une partie.
#![allow(dead_code)]

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};

use organizer_core::trash::{RestoreError, Trash, TrashedItem};

pub struct DirTrash {
    pub dir: PathBuf,
    counter: Cell<u32>,
    pub broken: bool,
    /// Simule une corbeille vidée entre-temps : `restore` ne retrouve plus rien.
    pub emptied: bool,
}

impl DirTrash {
    pub fn new(dir: &Path) -> Self {
        DirTrash {
            dir: dir.to_path_buf(),
            counter: Cell::new(0),
            broken: false,
            emptied: false,
        }
    }

    /// Nombre d'éléments présents dans la corbeille.
    pub fn len(&self) -> std::io::Result<usize> {
        Ok(fs::read_dir(&self.dir)?.count())
    }
}

impl Trash for DirTrash {
    fn trash(&self, path: &Path) -> Result<TrashedItem, String> {
        if self.broken {
            return Err("corbeille indisponible".into());
        }
        self.counter.set(self.counter.get() + 1);
        let name = path.file_name().ok_or("sans nom")?.to_string_lossy();
        let target = self.dir.join(format!("{}-{name}", self.counter.get()));
        fs::rename(path, &target).map_err(|e| e.to_string())?;
        Ok(TrashedItem {
            original: path.to_path_buf(),
            in_trash: Some(target),
            os_id: None,
            identity: None,
            at_unix: 0,
        })
    }

    fn restore(&self, item: &TrashedItem) -> Result<(), RestoreError> {
        if fs::symlink_metadata(&item.original).is_ok() {
            return Err(RestoreError::Occupied);
        }
        let from = item
            .in_trash
            .as_ref()
            .filter(|_| !self.emptied)
            .ok_or_else(|| RestoreError::Gone("introuvable".into()))?;
        fs::rename(from, &item.original).map_err(|e| RestoreError::Other(e.to_string()))
    }
}
