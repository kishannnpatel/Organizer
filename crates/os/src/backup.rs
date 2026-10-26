//! État de Time Machine, lu sans droits administrateur : `tmutil destinationinfo` (disques
//! configurés) et les préférences de Time Machine converties en XML par `plutil` (dates des
//! sauvegardes). Ailleurs que sur macOS : aucune sauvegarde connue.

use organizer_core::backup::TimeMachine;

/// Ce que Time Machine dit de lui-même sur ce Mac.
pub fn time_machine() -> TimeMachine {
    #[cfg(target_os = "macos")]
    {
        use organizer_core::backup::{destinations, last_snapshot};
        let destinations = crate::command::run("/usr/bin/tmutil", &["destinationinfo"])
            .map(|out| destinations(&out))
            .unwrap_or_default();
        let last_backup = crate::command::run(
            "/usr/bin/plutil",
            &[
                "-convert",
                "xml1",
                "-o",
                "-",
                "/Library/Preferences/com.apple.TimeMachine.plist",
            ],
        )
        .and_then(|xml| last_snapshot(&xml));
        TimeMachine {
            destinations,
            last_backup,
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        TimeMachine::default()
    }
}

/// Nombre d'instantanés locaux de Time Machine sur le disque de démarrage (`None` si macOS ne
/// répond pas, ou ailleurs que sur macOS).
pub fn local_snapshots() -> Option<usize> {
    #[cfg(target_os = "macos")]
    {
        crate::command::run("/usr/bin/tmutil", &["listlocalsnapshots", "/"])
            .map(|out| organizer_core::backup::local_snapshots(&out))
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}
