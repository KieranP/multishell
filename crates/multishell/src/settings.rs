//! Multishell > Settings: every project's settings and each one's own, in one
//! window with a sidebar of pages. See docs/design/settings/window-and-pages.md.

mod action_drag;
mod action_keys;
mod agent_hooks;
mod app_pages;
#[cfg(test)]
mod choices_tests;
mod command_line_tool;
mod fonts;
mod host_tools;
mod inherited;
#[cfg(test)]
mod keyboard_tests;
mod labels;
#[cfg(test)]
mod layout_tests;
mod light_or_dark;
mod location;
#[cfg(test)]
mod opening_and_quitting_tests;
mod override_table;
mod page_field;
mod project_icon;
mod project_pages;
#[cfg(test)]
mod screen_reader_tests;
#[cfg(test)]
mod shared_settings_tests;
mod shell_choice;
pub(crate) mod shortcuts;
mod shortcuts_page;
#[cfg(test)]
mod shortcuts_tests;
mod sidebar;
mod trust_card;
mod window;

use gpui::{
    AnyWindowHandle, App, AppContext, Bounds, DisplayId, Global, TitlebarOptions, WindowBounds,
    WindowHandle, WindowOptions, point, px, size,
};
use multishell_core::model::project::ProjectId;
use multishell_platform::{SHOWS_WINDOW_FOR_CAPTURE, prepare_drawn_layer};
use multishell_ui::components::text_field::{
    DRAFT_KEY_CONTEXT, FocusNextField, FocusPreviousField,
};
use multishell_ui::key_binding::bind_keys_in;

use crate::app::{APP_ID, log_error};
use crate::screenshot;
use crate::workspace::workspace_window;

pub(crate) use app_pages::{FontUse, set_state_notifies, write_font};
pub(crate) use fonts::is_font_installed;
pub(crate) use location::{
    SettingsLocation, SettingsScope, SettingsSection, section_for_control_page,
};
pub(crate) use shell_choice::is_shell_choice;
use window::SettingsView;

/// A field has Tab from its own keys, but one that types it is left by Ctrl+Tab
/// (docs/design/shortcuts.md). The menus' Close Pane and Close Tab close the window.
pub(crate) fn bind_keys(cx: &mut App) {
    bind_keys_in(
        window::SIDEBAR_KEY_CONTEXT,
        vec![
            ("up", Box::new(window::ShowPreviousSection)),
            ("down", Box::new(window::ShowNextSection)),
        ],
        cx,
    );
    bind_keys_in(
        window::KEY_CONTEXT,
        vec![
            ("tab", Box::new(FocusNextField)),
            ("shift-tab", Box::new(FocusPreviousField)),
        ],
        cx,
    );
    bind_keys_in(
        &format!("{} > {DRAFT_KEY_CONTEXT}", window::KEY_CONTEXT),
        vec![
            ("ctrl-tab", Box::new(FocusNextField)),
            ("ctrl-shift-tab", Box::new(FocusPreviousField)),
        ],
        cx,
    );
}

/// The window's content, its 32 pt title band included.
const WINDOW_WIDTH: f32 = 860.0;
const WINDOW_HEIGHT: f32 = 640.0;
/// Centres macOS's 14 pt buttons in the sidebar's top band.
const TRAFFIC_LIGHT_INSET: f32 = 9.0;

/// The Settings window from the moment it is asked for, as GPUI makes one a
/// turn later. Gone once it closes.
enum SettingsWindow {
    /// Where it is to open.
    Opening(SettingsLocation),
    Open(WindowHandle<SettingsView>),
}

impl Global for SettingsWindow {}

fn open_window(cx: &App) -> Option<WindowHandle<SettingsView>> {
    match cx.try_global::<SettingsWindow>()? {
        SettingsWindow::Opening(_) => None,
        SettingsWindow::Open(handle) => Some(*handle),
    }
}

fn opening_location(cx: &App) -> Option<&SettingsLocation> {
    match cx.try_global::<SettingsWindow>()? {
        SettingsWindow::Opening(location) => Some(location),
        SettingsWindow::Open(_) => None,
    }
}

/// `closed` where it is the one kept, so a window replaced since cannot take
/// its successor's place; `None` is one still opening.
fn forget_window(closed: Option<AnyWindowHandle>, cx: &mut App) {
    if cx.has_global::<SettingsWindow>() && window_handle(cx) == closed {
        cx.remove_global::<SettingsWindow>();
    }
}

pub(crate) fn window_handle(cx: &App) -> Option<AnyWindowHandle> {
    open_window(cx).map(WindowHandle::into)
}

#[cfg(test)]
pub(crate) fn is_open_for_test(cx: &App) -> bool {
    open_window(cx).is_some()
}

/// Whether it has the keyboard.
pub(crate) fn is_in_front(cx: &App) -> bool {
    open_window(cx).is_some_and(|handle| cx.active_window() == Some(handle.into()))
}

/// A page opened while its project's host was away asks it now.
pub(crate) fn host_connected(host: &str, cx: &mut App) {
    if open_window(cx).is_some() {
        let location = current_location(cx);
        host_tools::host_connected(host, &location, cx);
    }
}

/// A stand-in set or cleared answers for both tools on the Integrations page too.
pub(crate) fn service_tools_changed(cx: &mut App) {
    if open_window(cx).is_some() {
        let location = current_location(cx);
        host_tools::service_tools_changed(&location, cx);
    }
}

/// Where the window is, or where it would open.
pub(crate) fn current_location(cx: &App) -> SettingsLocation {
    open_window(cx)
        .and_then(|handle| handle.read(cx).ok())
        .map(SettingsView::location)
        .or_else(|| opening_location(cx))
        .cloned()
        .unwrap_or(SettingsLocation::START)
}

/// A quit tells no field that it was left.
pub(crate) fn save_unsaved_fields(cx: &mut App) {
    if let Some(handle) = open_window(cx) {
        let _closed = handle.update(cx, |view, _, cx| view.save_unsaved_fields(cx));
    }
}

/// Opens the window, or brings it forward, at `location` with the search
/// cleared; `None` keeps the page it shows.
pub(crate) fn show(location: Option<SettingsLocation>, cx: &mut App) {
    let is_unattended = screenshot::is_unattended_run();
    if let Some(handle) = open_window(cx) {
        let shown = handle.update(cx, |view, window, cx| {
            if let Some(location) = location.clone() {
                view.show_unfiltered(location, window, cx);
            }
            if !is_unattended {
                window.activate_window();
            }
        });
        if shown.is_ok() {
            return;
        }
        forget_window(Some(handle.into()), cx);
    }
    let is_opening = opening_location(cx).is_some();
    let start = location.unwrap_or_else(|| current_location(cx));
    cx.set_global(SettingsWindow::Opening(start));
    if !is_opening {
        // A menu item is handled inside the workspace window, whose screen
        // cannot be read until that ends.
        cx.defer(move |cx| open(is_unattended, cx));
    }
}

/// The screen the workspace window is on; `None` is the system's main one.
fn workspace_display(cx: &mut App) -> Option<DisplayId> {
    workspace_window(cx)?
        .update(cx, |_, window, cx| window.display(cx))
        .ok()
        .flatten()
        .map(|display| display.id())
}

fn open(is_unattended: bool, cx: &mut App) {
    // Hidden again before the turn that asked for it ended.
    let Some(start) = opening_location(cx).cloned() else {
        return;
    };
    let display_id = workspace_display(cx);
    let window_size = size(px(WINDOW_WIDTH), px(WINDOW_HEIGHT));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            display_id,
            window_size,
            cx,
        ))),
        display_id,
        titlebar: Some(TitlebarOptions {
            title: Some(labels::section_title(start.section).into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(TRAFFIC_LIGHT_INSET), px(TRAFFIC_LIGHT_INSET))),
        }),
        focus: !is_unattended,
        show: !is_unattended || SHOWS_WINDOW_FOR_CAPTURE,
        is_resizable: false,
        is_minimizable: false,
        app_id: Some(APP_ID.to_owned()),
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        window.resize(window_size);
        window.defer(cx, |window, _| prepare_drawn_layer(window));
        window.on_window_should_close(cx, |window, cx| {
            forget_window(Some(window.window_handle()), cx);
            true
        });
        cx.new(|cx| SettingsView::new(start, window, cx))
    });
    cx.spawn(async move |cx| match opened.await {
        Ok(handle) => cx.update(|cx| keep_opened(handle, cx)),
        Err(error) => {
            log_error("opening the Settings window", &error);
            cx.update(|cx| forget_window(None, cx));
        }
    })
    .detach();
}

/// At the page asked for last. One hidden while the system made it goes, as
/// does a second made for a hide and a show in that time.
fn keep_opened(handle: WindowHandle<SettingsView>, cx: &mut App) {
    let Some(location) = opening_location(cx).cloned() else {
        let _closed = handle.update(cx, |_, window, _| window.remove_window());
        return;
    };
    cx.set_global(SettingsWindow::Open(handle));
    let shown = handle.update(cx, |view, window, cx| {
        if *view.location() != location {
            view.show_unfiltered(location, window, cx);
        }
    });
    if shown.is_err() {
        forget_window(Some(handle.into()), cx);
    }
}

/// Multishell > Settings: All Projects' General the first time, else where it was.
pub(crate) fn show_from_menu(cx: &mut App) {
    show(None, cx);
}

/// A project's menu item: its General page, the search cleared.
pub(crate) fn show_project(project: &ProjectId, cx: &mut App) {
    show_project_page(project, SettingsSection::General, cx);
}

/// The play menu's Edit Actions… and Review and Trust….
pub(crate) fn show_project_actions(project: &ProjectId, cx: &mut App) {
    show_project_page(project, SettingsSection::Actions, cx);
}

fn show_project_page(project: &ProjectId, section: SettingsSection, cx: &mut App) {
    let scope = SettingsScope::Project(project.clone());
    show(Some(SettingsLocation { scope, section }), cx);
}

pub(crate) fn close(cx: &mut App) {
    if let Some(handle) = open_window(cx) {
        let _closed = handle.update(cx, |_, window, _| window.remove_window());
    }
    forget_window(window_handle(cx), cx);
}
