//! Espace Photographe (docs/SPEC-photo.md, PLAN §10) : trier, noter et organiser photos et
//! vidéos, derrière un mot de passe. Construit par incréments : P1 les règles d'utilisation,
//! P2 le verrou et le coffre chiffré.

pub mod lock;
pub mod rules;
pub mod vault;
