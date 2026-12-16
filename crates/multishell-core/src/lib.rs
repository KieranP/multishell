//! The state file's model, the store that loads and saves it, and the Swift-exact JSON it
//! and the helper's socket use. No GPUI and no runtime, so the app and the daemon link it.

pub mod file_write;
pub mod integrations;
pub mod model;
pub mod on_disk;
pub mod shared;
pub mod store;
mod trimming;
