//! A terminal pane: a session on a host's daemon, drawn from the pane's own
//! libghostty screen with the user's Ghostty configuration.

#[cfg(test)]
pub(crate) mod daemon_session_for_test;
mod file_path_text;
mod link_clicks;
mod pasted_images;
mod secure_entry;
mod terminal_pane;
pub(crate) mod unsafe_paste_sheet;
mod written_text;

use std::path::PathBuf;

use gpui::App;
use multishell_core::model::project::HostName;
#[cfg(test)]
use multishell_terminal::config::TerminalSettings;
#[cfg(test)]
use multishell_terminal::loaded_settings::LoadedSettings;
use multishell_terminal::loaded_settings::SettingsBeingRead;
use multishell_ui::appearance::load_embedded_faces;

use crate::app::log_error;
pub(crate) use file_path_text::{FileMentions, file_path_text};
#[cfg(test)]
pub(crate) use link_clicks::take_asked_links_for_test;
#[cfg(test)]
pub(crate) use terminal_pane::PANE_SELECTOR;
pub(crate) use terminal_pane::{
    FIND_FIELD_KEY_CONTEXT, FIND_KEY_CONTEXT, FocusMarks, InputSource, RunFirst, TerminalPane,
    TerminalPaneEvent,
};

pub(crate) fn init(settings: SettingsBeingRead, cx: &mut App) {
    if let Err(error) = load_embedded_faces(cx) {
        log_error("loading the terminal font", &error);
    }
    settings.wait_and_load(cx);
    secure_entry::give_up_at_quit(cx);
}

/// As `init`, with the settings read from `home` rather than the account's.
#[cfg(test)]
pub(crate) fn init_for_test(home: &std::path::Path, cx: &mut App) {
    init(SettingsBeingRead::of_home_for_test(home), cx);
}

/// The key a pane pastes at by default on this platform.
#[cfg(test)]
pub(crate) const PASTE_KEY: &str = match cfg!(target_os = "macos") {
    true => "cmd-v",
    false => "ctrl-shift-v",
};

/// A reread that found `change` made to the file.
#[cfg(test)]
pub(crate) fn change_settings_for_test(change: impl FnOnce(&mut TerminalSettings), cx: &mut App) {
    change(&mut cx.global_mut::<LoadedSettings>().settings);
}

/// Where a worktree's shells start, and the variables naming it they find.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ShellHome {
    pub(crate) directory: PathBuf,
    pub(crate) environment: Vec<(String, String)>,
    /// `None` for this machine.
    pub(crate) host: Option<HostName>,
    /// `None` for the host's login shell.
    pub(crate) shell: Option<PathBuf>,
}
