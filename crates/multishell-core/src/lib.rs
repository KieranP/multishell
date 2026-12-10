//! The workspace as the state file holds it, the store that loads and saves
//! it, and the Swift-exact JSON both it and the helper's socket are written in.
//! No GPUI and no runtime, so the app and the daemon both link it.

mod file_write;
pub mod integrations;
pub mod model;
pub mod on_disk;
pub mod shared;
pub mod store;
mod trimming;
