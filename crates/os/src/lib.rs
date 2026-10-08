//! Adaptateurs par système : implémentations des traits du cœur (`organizer-core`).

mod cloud;
pub mod health;
mod trash;

pub use cloud::NativeCloud;
pub use trash::NativeTrash;
