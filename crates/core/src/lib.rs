//! Cœur de l'organisateur.
//!
//! Ce crate ne dépend d'aucun système d'exploitation : tout ce qui est spécifique passe
//! par des traits implémentés ailleurs (voir docs/PLAN.md §1.2).

pub mod analysis;
pub mod archive;
pub mod assistant;
pub mod backup;
pub mod cloud;
pub mod demo;
pub mod disks;
pub mod exec;
pub mod forbidden;
pub mod identity;
pub mod journal;
pub mod kits;
pub mod learn;
pub mod papers;
pub mod parallel;
pub mod pdf;
pub mod plan;
pub mod policy;
pub mod scan;
pub mod traces;
pub mod trash;

/// Nom et version du cœur, affichés dans l'interface pour savoir quel binaire tourne.
pub fn build_info() -> BuildInfo {
    BuildInfo {
        name: env!("CARGO_PKG_NAME"),
        version: env!("CARGO_PKG_VERSION"),
    }
}

/// Identité du cœur compilé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildInfo {
    pub name: &'static str,
    pub version: &'static str,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_info_reflects_the_crate_manifest() {
        let info = build_info();
        assert_eq!(info.name, "organizer-core");
        assert!(!info.version.is_empty());
    }
}
