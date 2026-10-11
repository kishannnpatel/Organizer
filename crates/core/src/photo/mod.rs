//! Espace Photographe (docs/SPEC-photo.md, PLAN §10) : trier, noter et organiser photos et
//! vidéos, derrière un mot de passe. Construit par incréments : P1 les règles d'utilisation,
//! P2 le verrou et le coffre chiffré, P3 l'import vérifié depuis une carte, P5 et P6 le tri
//! au clavier et les paires RAW + JPEG, P7 et suivants les suggestions de qualité.

pub mod backup;
pub mod cull;
pub mod export;
pub mod gps;
pub mod import;
pub mod lock;
pub mod quality;
pub mod rules;
pub mod vault;
pub mod xmp;
