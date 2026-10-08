//! Affiche la santé de la machine : `cargo run -p organizer-os --example sante`.

fn main() {
    let h = organizer_os::health::snapshot();
    println!(
        "CPU {:.0} % · mémoire {} / {} Mo",
        h.cpu_percent,
        h.memory_used / 1_048_576,
        h.memory_total / 1_048_576
    );
    for s in h.sensors.iter().take(8) {
        println!("  {:<40} {:.1} °C", s.label, s.celsius);
    }
    for b in &h.batteries {
        println!(
            "  batterie {:.0} % · santé {:.0} % · {:?} cycles",
            b.charge_percent, b.health_percent, b.cycles
        );
    }
}
