//! The only OS branches in the crate: how a path is spelled as an id.
//! Everything else here is the same on macOS and Linux.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

#[cfg(target_os = "linux")]
pub use linux::{canonical_path_text, foundation_path_text};
#[cfg(target_os = "macos")]
pub use macos::{canonical_path_text, foundation_path_text};
