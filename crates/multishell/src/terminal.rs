//! A terminal pane: a session on a host's daemon, drawn from the pane's own
//! libghostty screen with the user's Ghostty configuration.

mod active_keybinds;
mod background_image;
mod cell_sprites;
mod composed_text;
mod config;
mod cursor_blink;
#[cfg(test)]
pub(crate) mod daemon_session_for_test;
mod file_path_text;
mod font_lines;
mod frame;
mod grid_geometry;
mod input;
mod line_metrics;
mod link_clicks;
mod links;
mod named_faces;
mod pasted_images;
mod path_links;
mod pointer_routing;
mod pointer_style;
mod prompt_marks;
mod row_layout;
mod row_lines;
mod screen;
mod secure_entry;
mod terminal_colors;
mod terminal_font;
mod terminal_pane;
pub(crate) mod unsafe_paste_sheet;
mod wheel_scroll;
mod written_text;

use std::path::PathBuf;

use gpui::{App, Global};
use multishell_core::model::project::HostName;

use crate::app::log_error;
use config::TerminalSettings;
pub(crate) use config::{KeybindAction, WindowAction};

pub(crate) use file_path_text::{FileMentions, file_path_text};
#[cfg(test)]
pub(crate) use link_clicks::take_asked_links_for_test;
#[cfg(target_os = "macos")]
pub(crate) use pointer_routing::extra_program_button;
pub(crate) use terminal_font::{EMBEDDED_FACES, EMBEDDED_FAMILY};
#[cfg(test)]
pub(crate) use terminal_pane::PANE_SELECTOR;
pub(crate) use terminal_pane::{
    AUTOSCROLL_INTERVAL, FIND_FIELD_KEY_CONTEXT, FIND_KEY_CONTEXT, FocusMarks, RunFirst,
    TerminalPane, TerminalPaneEvent,
};

/// The user's Ghostty configuration as last read, and where it was read
/// from. Panes follow it as it changes.
struct LoadedSettings {
    settings: TerminalSettings,
    home: PathBuf,
    xdg_config_home: Option<PathBuf>,
}

impl Global for LoadedSettings {}

/// A reread is queued for the end of this update, so the panes that come
/// to the front together read the files once.
#[derive(Default)]
struct SettingsRereadQueued(bool);

impl Global for SettingsRereadQueued {}

pub(crate) fn init(cx: &mut App) {
    if let Err(error) = terminal_font::load_embedded_faces(cx) {
        log_error("loading the terminal font", &error);
    }
    let xdg_config_home = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    load_settings(home_directory(), xdg_config_home, cx);
    secure_entry::give_up_at_quit(cx);
}

/// As `init`, with the settings read from `home` rather than the account's.
#[cfg(test)]
pub(crate) fn init_for_test(home: &std::path::Path, cx: &mut App) {
    if let Err(error) = terminal_font::load_embedded_faces(cx) {
        log_error("loading the terminal font", &error);
    }
    load_settings(home.to_path_buf(), None, cx);
    secure_entry::give_up_at_quit(cx);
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

fn load_settings(home: PathBuf, xdg_config_home: Option<PathBuf>, cx: &mut App) {
    cx.set_global(LoadedSettings {
        settings: TerminalSettings::load(&home, xdg_config_home.as_deref()),
        home,
        xdg_config_home,
    });
    background_image::follow_background_image(cx);
}

/// The file is edited in another app, so coming back to this one is when
/// it can have changed; Swift read it again on each activation.
pub(crate) fn queue_settings_reread(cx: &mut App) {
    if cx.default_global::<SettingsRereadQueued>().0 {
        return;
    }
    cx.global_mut::<SettingsRereadQueued>().0 = true;
    cx.defer(|cx| {
        cx.global_mut::<SettingsRereadQueued>().0 = false;
        reread_settings(cx);
    });
}

/// Only a change reaches the panes.
fn reread_settings(cx: &mut App) {
    let loaded = cx.global::<LoadedSettings>();
    let settings = TerminalSettings::load(&loaded.home, loaded.xdg_config_home.as_deref());
    if settings != loaded.settings {
        cx.global_mut::<LoadedSettings>().settings = settings;
        background_image::follow_background_image(cx);
    }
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

/// The account's home folder, where the terminal settings are read from.
pub(crate) fn home_directory() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::TestAppContext;

    use super::*;

    fn write_config(home: &std::path::Path, text: &str) {
        let folder = home.join(".config/ghostty");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("config"), text).unwrap();
    }

    #[test]
    fn coming_back_to_the_app_picks_up_a_changed_config() {
        let home = tempfile::tempdir().unwrap();
        write_config(home.path(), "cursor-style-blink = true\n");
        let cx = TestAppContext::single();
        let changes = Rc::new(Cell::new(0));
        let _observer = cx.update(|cx| {
            load_settings(home.path().to_path_buf(), None, cx);
            let changes = changes.clone();
            cx.observe_global::<LoadedSettings>(move |_| changes.set(changes.get() + 1))
        });
        write_config(home.path(), "cursor-style-blink = false\n");
        cx.update(|cx| {
            queue_settings_reread(cx);
            queue_settings_reread(cx);
        });
        cx.run_until_parked();
        let blinks = cx.update(|cx| cx.global::<LoadedSettings>().settings.cursor_blinks);
        assert_eq!(blinks, Some(false));
        assert_eq!(changes.get(), 1);
    }

    #[test]
    fn an_unchanged_config_reaches_no_pane() {
        let home = tempfile::tempdir().unwrap();
        write_config(home.path(), "cursor-style-blink = true\n");
        let cx = TestAppContext::single();
        let changes = Rc::new(Cell::new(0));
        let _observer = cx.update(|cx| {
            load_settings(home.path().to_path_buf(), None, cx);
            let changes = changes.clone();
            cx.observe_global::<LoadedSettings>(move |_| changes.set(changes.get() + 1))
        });
        cx.update(queue_settings_reread);
        cx.run_until_parked();
        assert_eq!(changes.get(), 0);
    }
}
