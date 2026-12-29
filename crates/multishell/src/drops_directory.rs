//! This machine's drops directory: files made for a pane to be typed the path
//! of. See docs/design/terminals/paste-and-drop.md.

use std::path::PathBuf;
use std::time::SystemTime;

use gpui::{App, Global};
use multishell_daemon::drops_directory::sweep;

use crate::account_folders::state_paths;
use crate::app::log_error;

/// Unset in a test that names no scratch one, which then saves nothing.
pub(crate) struct DropsDirectory(pub(crate) PathBuf);

impl Global for DropsDirectory {}

pub(crate) fn start(cx: &mut App) {
    let Some(paths) = state_paths() else {
        return;
    };
    let drops = paths.drops_directory();
    cx.set_global(DropsDirectory(drops.clone()));
    cx.background_executor()
        .spawn(async move {
            if let Err(error) = sweep(&drops, SystemTime::now()) {
                log_error("sweeping the drops directory", &error);
            }
        })
        .detach();
}
