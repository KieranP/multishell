//! The account's folders on this machine: its home, and this build's state folder.

use std::path::PathBuf;

use multishell_daemon::StatePaths;

/// The account's home folder on this machine.
pub(crate) fn home_directory() -> Option<PathBuf> {
    std::env::home_dir()
}

/// This build's state folder. A test gets none, so it never reads the
/// account's widths or themes.
pub(crate) fn state_paths() -> Option<StatePaths> {
    if cfg!(test) {
        None
    } else {
        StatePaths::for_this_build()
    }
}
