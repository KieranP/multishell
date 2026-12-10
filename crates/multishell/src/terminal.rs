//! A terminal pane: a session on a host's daemon, drawn from the pane's own
//! libghostty screen with the user's Ghostty configuration.

mod config;
mod frame;
mod grid_geometry;
mod input;
mod row_layout;
mod screen;
mod terminal_colors;
mod terminal_font;
mod terminal_pane;
mod wheel_scroll;

use std::path::PathBuf;

use gpui::{App, Global};
use multishell_core::model::project::HostName;

use crate::app::log_error;
use config::TerminalSettings;

pub(crate) use terminal_font::EMBEDDED_FAMILY as MONOSPACED_FAMILY;
pub(crate) use terminal_pane::{TerminalPane, TerminalPaneEvent};

/// The user's Ghostty configuration as the app read it at launch.
struct LoadedSettings(TerminalSettings);

impl Global for LoadedSettings {}

pub(crate) fn init(cx: &mut App) {
    if let Err(error) = terminal_font::load_embedded_faces(cx) {
        log_error("loading the terminal font", &error);
    }
    let home = home_directory();
    let xdg_config_home = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    cx.set_global(LoadedSettings(TerminalSettings::load(
        &home,
        xdg_config_home.as_deref(),
    )));
}

/// Where a worktree's shells start, and the variables naming it they find.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ShellHome {
    pub(crate) directory: PathBuf,
    pub(crate) environment: Vec<(String, String)>,
    /// `None` for this machine.
    pub(crate) host: Option<HostName>,
}

/// The account's home folder, where the terminal settings are read from.
pub(crate) fn home_directory() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from)
}
