use std::path::PathBuf;
use std::time::Duration;

use gpui::{App, TitlebarOptions, WindowBounds, WindowOptions, point, prelude::*, px};
use multishell_daemon::{
    BroughtForward, ClientError, accept_program_pngs, bring_running_copy_forward,
};
use multishell_platform::{bring_app_forward, prepare_drawn_layer};
use multishell_subprocess::open_file_limit::raise_open_file_limit;
use multishell_terminal::loaded_settings::SettingsBeingRead;
use multishell_ui::appearance::Appearance;
use multishell_ui::control_words::ControlWords;
use multishell_ui::fonts::chosen_ui_font_family;
use multishell_ui::icons::Icons;
use multishell_ui::metrics::{DEFAULT_UI_FONT_SIZE, Metrics};
use multishell_ui::theme::{Theme, default_theme};
use multishell_ui::{clipboard, keyboard_layout};

use crate::account_folders::{home_directory, state_paths};
use crate::app_identity::{APP_ID, APP_NAME};
use crate::dialogs::alerts::show_alerts_before_window;
#[cfg(target_os = "linux")]
use crate::files;
use crate::hosts::{Hosts, tell_daemon_did_not_start};
use crate::run_request::{self, takes_no_focus};
use crate::themes::{self, theme_or_default};
use crate::window_frame::{self, MINIMUM_WINDOW_SIZE};
use crate::words::t;
use crate::workspace::{Workspace, always_read_as_in_front};
use crate::workspace_state::{self, saved_workspace};
use crate::{
    drops_directory, git_state, helper_hand_over, menus, notifications, review_comments,
    screenshot, terminal, worktrees,
};
#[cfg(target_os = "macos")]
use crate::{quitting, tabs};

pub(crate) use multishell_core::process_log::log_error;

/// Centres macOS's 14 pt buttons in the 40 pt header band, and sets them as
/// far in from the window's left edge.
const TRAFFIC_LIGHT_INSET: f32 = 13.0;
const SHELL_SETTLE_BEFORE_SHOT: Duration = Duration::from_secs(1);

/// Long for a running copy to answer; one still opening its window is waited for.
const RUNNING_COPY_PATIENCE: Duration = Duration::from_secs(5);

/// Lets go of a request already sent, but for logging its failure.
pub(crate) fn log_failure(
    what: &'static str,
    request: impl Future<Output = Result<(), ClientError>> + Send + 'static,
    cx: &App,
) {
    cx.background_spawn(async move {
        if let Err(error) = request.await {
            log_error(what, &error);
        }
    })
    .detach();
}

/// Before anything of the state folder is read, so a second copy writes nothing
/// there. One not brought forward goes on to its alert, the socket being held.
fn brings_running_copy_forward() -> bool {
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
    if brings_running_copy_forward() {
        return;
    }
    raise_open_file_limit();
    accept_program_pngs();
    let terminal_settings =
        SettingsBeingRead::of_account(home_directory().unwrap_or_else(|| PathBuf::from("/")));
    let application = gpui_platform::application().with_assets(Icons);
    // AppKit may look for the method only as it is given the delegate.
    #[cfg(target_os = "macos")]
    let system_quits = multishell_platform::take_system_quits();
    application.run(|cx: &mut App| {
        notifications::init(cx);
        workspace_state::load(cx);
        themes::watch_user_themes(cx);
        let (theme, ui_font_size) = saved_appearance(cx);
        cx.set_global(control_words());
        cx.set_global(Appearance {
            theme,
            metrics: Metrics::new(ui_font_size),
            ui_font_family: chosen_ui_font_family(saved_ui_font_name(cx).as_deref(), cx),
        });
        terminal::init(terminal_settings, cx);
        #[cfg(target_os = "linux")]
        multishell_ui::components::drawn_alert::init(cx);
        if let Err(error) = Hosts::start(cx) {
            tell_daemon_did_not_start(&error, cx);
        }
        // Once the socket is known to be ours: a second copy would take the running one's.
        if !workspace_state::yields_to_running_copy(cx) {
            notifications::withdraw_last_runs(cx);
        }
        let takes_no_focus = takes_no_focus();
        // Its window never comes to the front, and its git state must still be read.
        if takes_no_focus {
            always_read_as_in_front(cx);
        }
        git_state::start(cx);
        multishell_platform::refresh_reduce_motion(log_error, cx);
        worktrees::refresh_every_project(cx);
        worktrees::tell_if_git_is_missing(cx);
        keyboard_layout::init(menus::bind_keys_again, cx);
        menus::init(cx);
        #[cfg(target_os = "macos")]
        {
            if let Some(quits) = system_quits {
                quitting::answer_system_quits(quits, cx);
            }
            tabs::follow_extra_mouse_buttons(cx);
        }
        open_workspace_window(cx);
        review_comments::start(cx);
        drops_directory::start(cx);
        // One that takes no focus can be beside a copy whose pages these are.
        #[cfg(target_os = "linux")]
        if !takes_no_focus && !workspace_state::yields_to_running_copy(cx) {
            files::keep_browser_pages(cx);
        }
        if !takes_no_focus {
            bring_app_forward(cx);
        }
    });
}

/// What a control says by itself, such as a text field's menu.
pub(crate) fn control_words() -> ControlWords {
    ControlWords {
        copy: t!("action-copy"),
        cut: t!("menu-cut"),
        paste: t!("menu-paste"),
        more_info: t!("action-more-info"),
        more_below: t!("sheet-more-below"),
    }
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

fn open_workspace_window(cx: &mut App) {
    let screenshot_path = run_request::screenshot_path();
    let requested_size = run_request::window_size();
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
        focus: !takes_no_focus(),
        show: run_request::shows_windows(),
        app_id: Some(APP_ID.to_owned()),
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        // macOS 27 opens the content a point taller than asked; a resize holds.
        if let WindowBounds::Windowed(bounds) = window_bounds {
            window.resize(bounds.size);
        }
        window.defer(cx, |window, _| prepare_drawn_layer(window));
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
                    multishell_platform::refresh_reduce_motion(log_error, cx);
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
        Ok(_) => cx.update(show_alerts_before_window),
        Err(error) => log_error("opening the window", &error),
    })
    .detach();
}
