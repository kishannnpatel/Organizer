//! Adaptateurs par système : implémentations des traits du cœur (`organizer-core`).

mod claude;
mod cloud;
pub mod health;
pub mod secret;
mod spotlight;
mod trash;

pub use claude::{ANTHROPIC_URL, ClaudeHttp};
pub use cloud::NativeCloud;
pub use spotlight::SystemSpotlight;
pub use trash::NativeTrash;
