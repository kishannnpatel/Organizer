//! Espace Photographe (docs/SPEC-photo.md, PLAN §10), derrière un mot de passe : règles
//! d'utilisation (P1), verrou et coffre chiffré (P2), import vérifié depuis une carte (P3),
//! vérification des sauvegardes (P15). Le tri des photos et des vidéos (P4 à P14) a été
//! retiré le 2026-10-14.

pub mod backup;
pub mod import;
pub mod lock;
pub mod rules;
pub mod vault;
