//! How a path is spelled as an id.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

#[cfg(target_os = "linux")]
pub use linux::canonical_path_text;
#[cfg(target_os = "linux")]
pub(crate) use linux::saved_path_text;
#[cfg(target_os = "macos")]
pub use macos::canonical_path_text;
#[cfg(target_os = "macos")]
pub(crate) use macos::saved_path_text;
