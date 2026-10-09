//! Calcule l'empreinte SHA-256 du helper des ventilateurs (compilé avant l'app par
//! `scripts/helper.sh`) et l'inscrit dans l'application : seul ce binaire-là sera lancé en root.

#[path = "src/sha256.rs"]
#[allow(dead_code)]
mod sha256;

fn main() {
    let target = std::env::var("TARGET").unwrap_or_default();
    let ext = if target.contains("windows") {
        ".exe"
    } else {
        ""
    };
    let helper = format!("binaries/organizer-fan-{target}{ext}");
    println!("cargo:rerun-if-changed={helper}");
    // Absent (tests, clippy sans helper compilé) : empreinte vide, le mode manuel est refusé.
    let digest = std::fs::read(&helper)
        .map(|bytes| sha256::hex(&bytes))
        .unwrap_or_default();
    println!("cargo:rustc-env=ORGANIZER_FAN_SHA256={digest}");
    tauri_build::build();
}
