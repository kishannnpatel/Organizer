//! Adaptateurs par système : implémentations des traits du cœur (`organizer-core`).

pub mod backup;
mod claude;
mod cloud;
mod command;
pub mod disks;
pub mod health;
pub mod icloud;
pub mod ocr;
pub mod secret;
mod spotlight;
pub mod stamp;
pub mod traces;
mod trash;

pub use claude::{ANTHROPIC_URL, ClaudeHttp};
pub use cloud::NativeCloud;
pub use spotlight::SystemSpotlight;
pub use trash::NativeTrash;
