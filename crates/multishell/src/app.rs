use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Action, App, KeyBinding, KeyBindingContextPredicate, TitlebarOptions, WindowBounds,
    WindowOptions, point, prelude::*, px,
};

use multishell_core::model::settings::{ShortcutOverrides, ShortcutPlatform};
use multishell_daemon::{
    BroughtForward, StatePaths, accept_program_pngs, bring_running_copy_forward,
    raise_open_file_limit,
};

use crate::appearance::{Appearance, chosen_ui_font_family};
use crate::clipboard;
use crate::components::text_field;
use crate::drops_directory;
use crate::files;
use crate::files_panel;
use crate::find;
use crate::git_state;
use crate::helper_hand_over;
use crate::hosts::Hosts;
use crate::icons::Icons;
use crate::menus;
use crate::metrics::{DEFAULT_UI_FONT_SIZE, Metrics};
use crate::notifications;
use crate::platform;
use crate::project_actions::OfferedAction;
use crate::quick_switcher;
#[cfg(target_os = "macos")]
use crate::quitting;
use crate::review_comments;
use crate::screenshot;
use crate::settings;
use crate::shared_settings;
use crate::tabs;
use crate::terminal;
use crate::terminal::unsafe_paste_sheet;
use crate::theme::{self, Theme, default_theme, theme_or_default};
use crate::window_frame::{self, MINIMUM_WINDOW_SIZE};
use crate::window_requests::MainWindow;
use crate::workspace::{Workspace, show_alerts_before_window};
use crate::workspace_state::{self, saved_workspace};
use crate::worktrees;

pub(crate) use multishell_daemon::log_error;

pub(crate) const APP_NAME: &str = "Multishell";
/// The window's app id on Linux, which names the desktop entry make-app.sh writes.
pub(crate) const APP_ID: &str = match option_env!("MULTISHELL_LINUX_APP_ID") {
    Some(id) => id,
    None if cfg!(debug_assertions) => "multishell.debug",
    None => "multishell",
};
/// Centres macOS's 14 pt buttons in the 40 pt header band, and sets them as
/// far in from the window's left edge.
const TRAFFIC_LIGHT_INSET: f32 = 13.0;
const SHELL_SETTLE_BEFORE_SHOT: Duration = Duration::from_secs(1);

/// This build's state folder. A test gets none, so it never reads the
/// account's widths or themes.
pub(crate) fn state_paths() -> Option<StatePaths> {
    if cfg!(test) {
        None
    } else {
        StatePaths::for_this_build()
    }
}

fn takes_no_focus() -> bool {
    screenshot::requested_path().is_some() || screenshot::is_unattended_run()
}

/// Long for a running copy to answer; one still opening its window is waited for.
const RUNNING_COPY_PATIENCE: Duration = Duration::from_secs(5);

/// Before anything of the state folder is read, so a second copy writes nothing
/// there. One not brought forward goes on to its alert, the socket being held.
fn is_running_copy_brought_forward() -> bool {
    !takes_no_focus()
        && state_paths().is_some_and(|paths| {
            let socket = paths.socket_file();
            bring_running_copy_forward(&socket, RUNNING_COPY_PATIENCE) == BroughtForward::Done
        })
}

/// Starts the app and opens the workspace window; returns when the app quits,
/// or at once where a copy of this build was running and came forward.
pub fn run() {
    helper_hand_over::become_helper_if_asked();
    if is_running_copy_brought_forward() {
        return;
    }
    raise_open_file_limit();
    accept_program_pngs();
    let application = gpui_platform::application().with_assets(Icons);
    // AppKit may look for the method only as it is given the delegate.
    #[cfg(target_os = "macos")]
    let system_quits = platform::take_system_quits();
    application.run(|cx: &mut App| {
        notifications::init(cx);
        workspace_state::load(cx);
        theme::watch_user_themes(cx);
        let (theme, ui_font_size) = saved_appearance(cx);
        cx.set_global(Appearance {
            theme,
            metrics: Metrics::new(ui_font_size),
            ui_font_family: chosen_ui_font_family(saved_ui_font_name(cx).as_deref(), cx),
        });
        terminal::init(cx);
        #[cfg(target_os = "linux")]
        crate::components::drawn_alert::init(cx);
        if let Err(error) = Hosts::start(cx) {
            log_error("starting this machine's terminal daemon", &error);
        }
        // Once the socket is known to be ours: a second copy would take the running one's.
        if !workspace_state::yields_to_running_copy(cx) {
            notifications::withdraw_last_runs(cx);
        }
        let screenshot_path = screenshot::requested_path();
        let is_unattended = takes_no_focus();
        // No window of an unattended run comes to the front, and its git
        // state must still be read.
        git_state::start(is_unattended, cx);
        platform::follow_reduce_motion(cx);
        worktrees::refresh_every_project(cx);
        worktrees::tell_if_git_is_missing(cx);
        menus::init(cx);
        #[cfg(target_os = "macos")]
        {
            if let Some(quits) = system_quits {
                quitting::answer_system_quits(quits, cx);
            }
            tabs::follow_extra_mouse_buttons(cx);
        }
        open_workspace_window(cx, screenshot_path, is_unattended);
        review_comments::start(cx);
        drops_directory::start(cx);
        // An unattended run can be beside a copy whose pages these are.
        #[cfg(target_os = "linux")]
        if !is_unattended && !workspace_state::yields_to_running_copy(cx) {
            files::keep_browser_pages(cx);
        }
        if !is_unattended {
            cx.activate(true);
        }
    });
}

fn saved_ui_font_name(cx: &App) -> Option<String> {
    saved_workspace(cx).and_then(|it| it.appearance.ui_font_name.clone())
}

/// The theme and UI font size the state file names, the defaults where it
/// was not read.
fn saved_appearance(cx: &App) -> (&'static Theme, f32) {
    saved_workspace(cx).map_or((default_theme(), DEFAULT_UI_FONT_SIZE), |workspace| {
        let appearance = &workspace.appearance;
        (
            theme_or_default(&appearance.theme_id, cx),
            appearance.ui_font_size as f32,
        )
    })
}

/// Picks `mac` on macOS and `other` elsewhere. Off macOS a window command adds
/// Shift, as Ghostty's do, since Ctrl+letter belongs to readline and the tty.
pub(crate) fn window_keys(
    platform: ShortcutPlatform,
    mac: &'static str,
    other: &'static str,
) -> &'static str {
    match platform {
        ShortcutPlatform::Linux => other,
        ShortcutPlatform::Mac => mac,
    }
}

/// Binds every key afresh. GPUI gives one bound both everywhere and in the focused view to the
/// later, so a field's and a file tab's own come last.
pub(crate) fn bind_keys(
    shortcuts: &ShortcutOverrides,
    actions: &[Vec<OfferedAction>],
    cx: &mut App,
) {
    cx.clear_key_bindings();
    bind_keys_where(None, tabs::show_tab_shortcuts(), cx);
    bind_keys_where(None, menus::shortcuts(shortcuts, actions), cx);
    bind_keys_in(
        menus::GREYED_KEY_CONTEXT,
        menus::greyed_shortcuts(shortcuts, actions),
        cx,
    );
    bind_keys_in(files::KEY_CONTEXT, files::shortcuts(shortcuts), cx);
    bind_keys_in(text_field::KEY_CONTEXT, text_field::shortcuts(), cx);
    bind_keys_in(terminal::FIND_KEY_CONTEXT, find::shortcuts(shortcuts), cx);
    bind_keys_in(
        terminal::FIND_FIELD_KEY_CONTEXT,
        find::field_shortcuts(),
        cx,
    );
    bind_keys_in(files::FIND_FIELD_KEY_CONTEXT, find::field_shortcuts(), cx);
    bind_keys_in(
        files_panel::SEARCH_KEY_CONTEXT,
        files_panel::search_shortcuts(),
        cx,
    );
    bind_keys_in(
        text_field::MULTI_LINE_KEY_CONTEXT,
        text_field::multi_line_shortcuts(),
        cx,
    );
    bind_keys_in(
        text_field::DRAFT_KEY_CONTEXT,
        text_field::draft_shortcuts(),
        cx,
    );
    bind_keys_in(quick_switcher::KEY_CONTEXT, quick_switcher::shortcuts(), cx);
    bind_keys_in(
        quick_switcher::FIELD_KEY_CONTEXT,
        quick_switcher::field_shortcuts(),
        cx,
    );
    bind_keys_in(
        shared_settings::KEY_CONTEXT,
        shared_settings::shortcuts(),
        cx,
    );
    bind_keys_in(
        worktrees::SHEET_KEY_CONTEXT,
        worktrees::sheet_shortcuts(),
        cx,
    );
    bind_keys_in(
        unsafe_paste_sheet::KEY_CONTEXT,
        unsafe_paste_sheet::shortcuts(),
        cx,
    );
    #[cfg(target_os = "linux")]
    {
        use crate::components::drawn_alert;
        bind_keys_in(drawn_alert::KEY_CONTEXT, drawn_alert::shortcuts(), cx);
    }
    settings::bind_keys(cx);
}

/// Keys as GPUI spells them and the action they run.
pub(crate) type Shortcut = (&'static str, Box<dyn Action>);
/// One the user may have changed.
pub(crate) type OwnedShortcut = (String, Box<dyn Action>);

/// Binds each shortcut where the focused view's key context matches
/// `context`, `TextField` or `QuickSwitcher > TextField`.
pub(crate) fn bind_keys_in<K: AsRef<str>>(
    context: &str,
    shortcuts: Vec<(K, Box<dyn Action>)>,
    cx: &mut App,
) {
    match KeyBindingContextPredicate::parse(context) {
        Ok(predicate) => bind_keys_where(Some(Rc::new(predicate)), shortcuts, cx),
        Err(error) => log_error(&format!("reading the key context {context}"), &error),
    }
}

/// Everywhere for no `predicate`.
fn bind_keys_where<K: AsRef<str>>(
    predicate: Option<Rc<KeyBindingContextPredicate>>,
    shortcuts: Vec<(K, Box<dyn Action>)>,
    cx: &mut App,
) {
    for (keys, action) in shortcuts {
        let keys = keys.as_ref();
        match KeyBinding::load(keys, action, predicate.clone(), false, None, cx) {
            Ok(binding) => cx.bind_keys([binding]),
            Err(error) => log_error(&format!("binding {keys}"), &error),
        }
    }
}

/// An unattended run, a shot or a script driving the helper, never takes
/// focus from the user's work.
fn open_workspace_window(cx: &mut App, screenshot_path: Option<PathBuf>, is_unattended: bool) {
    let requested_size = screenshot::requested_window_size();
    let place = match requested_size {
        Some(window_size) => window_frame::centered(window_size, cx),
        None => window_frame::opening_place(cx),
    };
    let window_bounds = place.bounds;
    // A size asked for one run is not where the user left the window.
    let frame_file = window_frame::frame_file().filter(|_| requested_size.is_none());
    let options = WindowOptions {
        window_bounds: Some(window_bounds),
        display_id: place.screen,
        window_min_size: Some(MINIMUM_WINDOW_SIZE),
        titlebar: Some(TitlebarOptions {
            title: Some(APP_NAME.into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(TRAFFIC_LIGHT_INSET), px(TRAFFIC_LIGHT_INSET))),
        }),
        focus: !is_unattended,
        show: !is_unattended || screenshot::SHOWS_WINDOW_FOR_SHOT,
        app_id: Some(APP_ID.to_owned()),
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        // macOS 27 opens the content a point taller than asked; a resize holds.
        if let WindowBounds::Windowed(bounds) = window_bounds {
            window.resize(bounds.size);
        }
        if let Some(path) = screenshot_path {
            let handle = window.window_handle();
            // Queued behind the resize, which the platform applies on a later turn,
            // and after the first tab's shell has drawn its prompt.
            cx.spawn(async move |cx| {
                cx.background_executor()
                    .timer(SHELL_SETTLE_BEFORE_SHOT)
                    .await;
                let shot = handle.update(cx, |_, window, cx| {
                    screenshot::save_when_drawn_and_quit(window, cx, path);
                });
                if let Err(error) = shot {
                    log_error("taking the screenshot", &error);
                }
            })
            .detach();
        }
        cx.new(|cx| {
            cx.observe_window_activation(window, |_, window, cx| {
                if window.is_window_active() {
                    platform::follow_reduce_motion(cx);
                    clipboard::look(cx);
                }
            })
            .detach();
            if let Some(file) = frame_file {
                window_frame::keep(file, window, cx);
            }
            Workspace::new(window, cx)
        })
    });
    cx.spawn(async move |cx| match opened.await {
        Ok(handle) => cx.update(|cx| {
            cx.set_global(MainWindow(handle));
            show_alerts_before_window(cx);
        }),
        Err(error) => log_error("opening the window", &error),
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use gpui::{Keystroke, OperatingSystem};

    use super::*;
    use crate::components::drawn_alert;

    const SYSTEMS: [(ShortcutPlatform, OperatingSystem); 2] = [
        (ShortcutPlatform::Mac, OperatingSystem::Mac),
        (ShortcutPlatform::Linux, OperatingSystem::Linux),
    ];

    #[test]
    fn every_shortcut_parses_on_macos_and_linux() {
        for (platform, os) in SYSTEMS {
            let defaults = ShortcutOverrides::on(platform);
            let shortcuts = tabs::show_tab_shortcuts()
                .into_iter()
                .chain(find::field_shortcuts())
                .chain(text_field::shortcuts())
                .chain(text_field::multi_line_shortcuts())
                .chain(text_field::draft_shortcuts())
                .chain(files_panel::search_shortcuts())
                .chain(quick_switcher::shortcuts())
                .chain(quick_switcher::field_shortcuts())
                .chain(shared_settings::shortcuts())
                .chain(worktrees::sheet_shortcuts())
                .chain(unsafe_paste_sheet::shortcuts())
                .chain(drawn_alert::shortcuts())
                .map(|(keys, _)| keys.to_owned())
                .chain(files::shortcuts(&defaults).into_iter().map(|it| it.0))
                .chain(menus::shortcuts(&defaults, &[]).into_iter().map(|it| it.0));
            for keys in shortcuts {
                assert!(
                    Keystroke::parse_with_os(&keys, os).is_ok(),
                    "{keys} on {os:?}"
                );
            }
        }
    }

    #[test]
    fn no_two_window_shortcuts_share_keys() {
        for (platform, os) in SYSTEMS {
            let defaults = ShortcutOverrides::on(platform);
            let mut keys: Vec<String> = tabs::show_tab_shortcuts()
                .into_iter()
                .map(|(keys, _)| keys.to_owned())
                .chain(menus::shortcuts(&defaults, &[]).into_iter().map(|it| it.0))
                .collect();
            let count = keys.len();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), count, "{os:?}");
        }
    }

    #[test]
    fn no_window_shortcut_on_linux_takes_a_control_letter_from_the_shell() {
        let linux = ShortcutOverrides::on(ShortcutPlatform::Linux);
        let tab_keys = tabs::show_tab_shortcuts()
            .into_iter()
            .map(|(keys, _)| keys.to_owned());
        let menu_keys = menus::shortcuts(&linux, &[])
            .into_iter()
            .map(|(keys, _)| keys);
        for keys in tab_keys.chain(menu_keys) {
            let keystroke = Keystroke::parse_with_os(&keys, OperatingSystem::Linux).unwrap();
            let modifiers = keystroke.modifiers;
            let is_bare_control_letter = modifiers.control
                && !modifiers.shift
                && !modifiers.alt
                && !modifiers.platform
                && keystroke.key.len() == 1
                && keystroke.key.chars().all(|c| c.is_ascii_alphabetic());
            assert!(!is_bare_control_letter, "{keys}");
        }
    }
}
