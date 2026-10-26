//! Santé de la machine, en **lecture seule** (SPEC §3.9) : températures exposées par le
//! système, charge, mémoire, applications gourmandes, batterie, espace des disques.
//! Rien n'est écrit dans le matériel.

use sysinfo::{Components, Disks, MINIMUM_CPU_UPDATE_INTERVAL, ProcessesToUpdate, System};

/// Un capteur de température.
#[derive(Debug, Clone, PartialEq)]
pub struct Sensor {
    pub label: String,
    pub celsius: f32,
}

/// État de la batterie, tel que le système le rapporte.
#[derive(Debug, Clone, PartialEq)]
pub struct BatteryState {
    /// Charge, en pourcentage.
    pub charge_percent: f32,
    /// Capacité actuelle par rapport à la capacité d'origine, en pourcentage.
    pub health_percent: f32,
    pub cycles: Option<u32>,
}

/// Espace d'un disque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskSpace {
    pub name: String,
    pub available: u64,
    pub total: u64,
}

/// Photographie de l'état de la machine.
#[derive(Debug, Clone, PartialEq)]
pub struct Health {
    pub sensors: Vec<Sensor>,
    pub cpu_percent: f32,
    pub memory_used: u64,
    pub memory_total: u64,
    pub top_processes: Vec<(String, f32)>,
    pub batteries: Vec<BatteryState>,
    pub disks: Vec<DiskSpace>,
}

/// Mesure l'état de la machine (environ 0,2 s : la charge CPU se mesure sur un intervalle).
pub fn snapshot() -> Health {
    let mut system = System::new_all();
    std::thread::sleep(MINIMUM_CPU_UPDATE_INTERVAL);
    system.refresh_all();

    let mut sensors: Vec<Sensor> = Components::new_with_refreshed_list()
        .iter()
        .filter_map(|c| {
            c.temperature()
                .filter(|t| t.is_finite() && *t > 0.0)
                .map(|celsius| Sensor {
                    label: c.label().to_owned(),
                    celsius,
                })
        })
        .collect();
    sensors.sort_by(|a, b| b.celsius.total_cmp(&a.celsius));

    let mut top_processes: Vec<(String, f32)> = system
        .processes()
        .values()
        .map(|p| (p.name().to_string_lossy().into_owned(), p.cpu_usage()))
        .filter(|(_, cpu)| cpu.is_finite())
        .collect();
    top_processes.sort_by(|a, b| b.1.total_cmp(&a.1));
    top_processes.truncate(5);

    let batteries = starship_battery::Manager::new()
        .and_then(|m| m.batteries())
        .map(|list| {
            list.flatten()
                .map(|b| BatteryState {
                    charge_percent: b.state_of_charge().value * 100.0,
                    health_percent: b.state_of_health().value * 100.0,
                    cycles: b.cycle_count(),
                })
                .collect()
        })
        .unwrap_or_default();

    let disks = distinct_disks(
        Disks::new_with_refreshed_list()
            .iter()
            .map(|d| DiskSpace {
                name: d.name().to_string_lossy().into_owned(),
                available: d.available_space(),
                total: d.total_space(),
            })
            .collect(),
    );

    Health {
        sensors,
        cpu_percent: system.global_cpu_usage(),
        memory_used: system.used_memory(),
        memory_total: system.total_memory(),
        top_processes,
        batteries,
        disks,
    }
}

/// Un disque par espace : sous macOS, le volume système et le volume de données (APFS)
/// partagent le même espace et le même nom (« Macintosh HD ») ; on n'en montre qu'un.
pub fn distinct_disks(disks: Vec<DiskSpace>) -> Vec<DiskSpace> {
    let mut out: Vec<DiskSpace> = Vec::new();
    for disk in disks {
        if !out
            .iter()
            .any(|d| d.name == disk.name && d.total == disk.total)
        {
            out.push(disk);
        }
    }
    out
}

/// Température la plus haute exposée par le système (garde-fou du ventilateur manuel).
pub fn max_temperature() -> Option<f32> {
    Components::new_with_refreshed_list()
        .iter()
        .filter_map(|c| c.temperature())
        .filter(|t| t.is_finite() && *t > 0.0 && *t < 150.0)
        .reduce(f32::max)
}

/// Charge de la première batterie, en pourcentage (aucune sur un ordinateur de bureau).
pub fn battery_percent() -> Option<f32> {
    starship_battery::Manager::new()
        .and_then(|m| m.batteries())
        .ok()?
        .flatten()
        .next()
        .map(|b| b.state_of_charge().value * 100.0)
}

/// Applications connues qui pilotent déjà les ventilateurs : deux pilotes en même temps se
/// disputeraient la consigne, donc le mode manuel est refusé tant qu'elles tournent.
const FAN_CONTROLLERS: [&str; 4] = ["Macs Fan Control", "TG Pro", "smcFanControl", "FanControl"];

/// Noms des pilotes de ventilateur tiers en cours d'exécution.
pub fn other_fan_controllers() -> Vec<String> {
    let mut system = System::new();
    system.refresh_processes(ProcessesToUpdate::All, true);
    // macOS tronque les noms de processus à 15 ou 16 caractères : un préfixe long suffit.
    let mut found: Vec<String> = system
        .processes()
        .values()
        .filter_map(|p| {
            let name = p.name().to_string_lossy().into_owned();
            FAN_CONTROLLERS
                .iter()
                .find(|c| name == **c || (name.len() >= 12 && c.starts_with(name.as_str())))
                .map(|c| (*c).to_owned())
        })
        .collect();
    found.sort();
    found.dedup();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_snapshot_is_coherent() {
        let health = snapshot();
        assert!(health.memory_total > 0);
        assert!(health.memory_used <= health.memory_total);
        assert!((0.0..=100.0 * 64.0).contains(&health.cpu_percent));
        assert!(
            health
                .sensors
                .iter()
                .all(|s| s.celsius > 0.0 && s.celsius < 150.0)
        );
        assert!(health.disks.iter().all(|d| d.available <= d.total));
    }

    // Bug : « Macintosh HD » apparaissait deux fois dans Mon Mac (volumes système et
    // données d'APFS, même espace).
    #[test]
    fn the_two_apfs_volumes_of_one_disk_are_shown_once() {
        let disk = |name: &str, available: u64, total: u64| DiskSpace {
            name: name.into(),
            available,
            total,
        };
        let shown = distinct_disks(vec![
            disk("Macintosh HD", 500, 1000),
            disk("Macintosh HD", 501, 1000),
            disk("Clé USB", 10, 64),
        ]);
        assert_eq!(
            shown,
            vec![disk("Macintosh HD", 500, 1000), disk("Clé USB", 10, 64)]
        );
    }
}
