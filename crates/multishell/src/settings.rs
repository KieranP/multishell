//! Multishell > Settings: every project's settings and each one's own, in one
//! window with a sidebar of pages. See Docs/design/settings.md.

mod action_drag;
mod action_keys;
mod agent_hooks;
mod app_pages;
#[cfg(test)]
mod choices_on_pages;
mod colors;
mod controls;
mod copy_button;
mod fonts;
mod form;
mod global_settings;
mod host_tools;
mod icon_palette;
mod inherited;
mod labels;
#[cfg(test)]
mod layout_on_pages;
mod location;
mod project_icon;
mod project_pages;
#[cfg(test)]
mod screen_reader_tests;
#[cfg(test)]
mod shared_settings_on_pages;
pub(crate) mod shortcuts;
#[cfg(test)]
mod shortcuts_on_page;
mod sidebar;
mod trust_card;
mod two_line_text;
mod window;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use gpui::{
    AnyWindowHandle, App, AppContext, Bounds, DisplayId, Global, TitlebarOptions, WindowBounds,
    WindowHandle, WindowOptions, point, px, size,
};
use multishell_daemon::control::{ControlRefusal, ControlReply, ControlSettingsPage};
use multishell_daemon::{Client, WindowAsk};

use crate::app::{APP_ID, bind_keys_in, log_error};
use crate::screenshot::{self, when_capturable, window_png};
use crate::window_requests::MainWindow;
use crate::workspace_state::saved_workspace;

pub(crate) use app_pages::is_executable;
pub(crate) use global_settings::{read_global_settings, write_global_setting};
use location::section_for_control_page;
pub(crate) use location::{SettingsLocation, SettingsScope, SettingsSection};
use window::SettingsView;

/// The arrows step through the sidebar's rows. The menus' Close Pane and
/// Close Tab close the window.
pub(crate) fn bind_keys(cx: &mut App) {
    bind_keys_in(
        window::SIDEBAR_KEY_CONTEXT,
        vec![
            ("up", Box::new(window::ShowPreviousSection)),
            ("down", Box::new(window::ShowNextSection)),
        ],
        cx,
    );
}

/// The window's content, as the Swift window's 860 by 608 below its 32 pt title band.
const WINDOW_WIDTH: f32 = 860.0;
const WINDOW_HEIGHT: f32 = 640.0;
/// Centres macOS's 14 pt buttons in the sidebar's top band.
const TRAFFIC_LIGHT_INSET: f32 = 9.0;

/// The Settings window, while it is open.
struct SettingsWindow(WindowHandle<SettingsView>);

impl Global for SettingsWindow {}

fn open_window(cx: &App) -> Option<WindowHandle<SettingsView>> {
    cx.try_global::<SettingsWindow>().map(|it| it.0)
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
fn current_location(cx: &App) -> SettingsLocation {
    open_window(cx)
        .and_then(|handle| handle.read(cx).ok())
        .map_or(SettingsLocation::START, |view| view.location().clone())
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
        cx.remove_global::<SettingsWindow>();
    }
    let start = location.unwrap_or(SettingsLocation::START);
    // A menu item is handled inside the workspace window, whose screen cannot
    // be read until that ends.
    cx.defer(move |cx| open_at(start, is_unattended, cx));
}

/// The screen the workspace window is on; `None` is the system's main one.
fn workspace_display(cx: &mut App) -> Option<DisplayId> {
    let workspace = cx.try_global::<MainWindow>()?.0;
    workspace
        .update(cx, |_, window, cx| window.display(cx))
        .ok()
        .flatten()
        .map(|display| display.id())
}

fn open_at(start: SettingsLocation, is_unattended: bool, cx: &mut App) {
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
        show: !is_unattended || screenshot::SHOWS_WINDOW_FOR_SHOT,
        is_resizable: false,
        is_minimizable: false,
        app_id: Some(APP_ID.to_owned()),
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        window.resize(window_size);
        window.on_window_should_close(cx, |_, cx| {
            cx.remove_global::<SettingsWindow>();
            true
        });
        cx.new(|cx| SettingsView::new(start, window, cx))
    });
    cx.spawn(async move |cx| match opened.await {
        Ok(handle) => cx.update(|cx| cx.set_global(SettingsWindow(handle))),
        Err(error) => log_error("opening the Settings window", &error),
    })
    .detach();
}

/// Multishell > Settings: All Projects' General the first time, else where it was.
pub(crate) fn show_from_menu(cx: &mut App) {
    show(None, cx);
}

/// A project's menu item: its General page, the search cleared.
pub(crate) fn show_project(project: &std::path::Path, cx: &mut App) {
    show_project_page(project, SettingsSection::General, cx);
}

/// The play menu's Edit Actions… and Review and Trust….
pub(crate) fn show_project_actions(project: &std::path::Path, cx: &mut App) {
    show_project_page(project, SettingsSection::Actions, cx);
}

fn show_project_page(project: &std::path::Path, section: SettingsSection, cx: &mut App) {
    let scope = SettingsScope::Project(project.to_path_buf());
    show(Some(SettingsLocation { scope, section }), cx);
}

pub(crate) fn close(cx: &mut App) {
    if let Some(handle) = open_window(cx) {
        let _closed = handle.update(cx, |_, window, _| window.remove_window());
    }
    cx.remove_global::<SettingsWindow>();
}

/// `ui show settings`, on All Projects at the page it was on; `ui hide settings` closes it.
pub(crate) fn show_settings(is_shown: bool, cx: &mut App) -> ControlReply {
    if is_shown {
        let location = current_location(cx).moved_to(SettingsScope::AllProjects);
        show(Some(location), cx);
    } else {
        close(cx);
    }
    ControlReply::done()
}

/// `ui show project-settings [PROJECT_ID]`; hiding closes the window only
/// while it shows a project. Docs/design/agents/command-line.md.
pub(crate) fn show_project_settings(
    is_shown: bool,
    project: Option<&str>,
    cx: &mut App,
) -> ControlReply {
    let shown = current_location(cx);
    if !is_shown {
        if shown.scope != SettingsScope::AllProjects {
            close(cx);
        }
        return ControlReply::done();
    }
    let scope = match scope_asked(true, project, cx) {
        Ok(scope) => scope,
        Err(refusal) => return ControlReply::refused(refusal),
    };
    // A project named opens as its menu item does; none brings the window up as it is.
    if project.is_some() || scope != shown.scope {
        let section = SettingsSection::General;
        show(Some(SettingsLocation { scope, section }), cx);
    } else {
        show(None, cx);
    }
    ControlReply::done()
}

/// As a sidebar row's click, on the scope the request names; nothing moves on a refusal.
pub(crate) fn show_page(
    page: ControlSettingsPage,
    is_in_project: bool,
    project: Option<&str>,
    cx: &mut App,
) -> ControlReply {
    let scope = match scope_asked(is_in_project, project, cx) {
        Ok(scope) => scope,
        Err(refusal) => return ControlReply::refused(refusal),
    };
    match section_for_control_page(page, &scope) {
        Ok(section) => {
            show(Some(SettingsLocation { scope, section }), cx);
            ControlReply::done()
        }
        Err(pages) => ControlReply::refused(ControlRefusal::NoSettingsPage { page, pages }),
    }
}

/// Whose settings a request asks for: a project named, else the one shown,
/// else the selection's or the only project.
fn scope_asked(
    is_in_project: bool,
    project: Option<&str>,
    cx: &App,
) -> Result<SettingsScope, ControlRefusal> {
    if !is_in_project {
        return Ok(SettingsScope::AllProjects);
    }
    let workspace = saved_workspace(cx);
    if let Some(id) = project {
        return workspace
            .and_then(|workspace| crate::window_requests::project_with_control_id(workspace, id))
            .map(|project| SettingsScope::Project(project.clone()))
            .ok_or_else(|| ControlRefusal::NoProject { id: id.to_owned() });
    }
    let shown = current_location(cx).scope;
    if shown != SettingsScope::AllProjects {
        return Ok(shown);
    }
    workspace
        .and_then(|workspace| {
            let selected = workspace
                .selected_worktree_id
                .as_deref()
                .and_then(|id| workspace.worktree(id))
                .map(|worktree| worktree.project_id.clone());
            let only = (workspace.projects.len() == 1).then(|| workspace.projects[0].id().clone());
            selected.or(only)
        })
        .map(SettingsScope::Project)
        .ok_or(ControlRefusal::NoProjectChosen {})
}

/// `debug screenshot --settings`, replied once the window has drawn.
pub(crate) fn screenshot(ask: WindowAsk, client: Client, cx: &mut App) {
    let Some(handle) = open_window(cx) else {
        return client.answer_window_request(
            ask,
            ControlReply::refused(ControlRefusal::ScreenshotFailed {}),
        );
    };
    let answering = client.clone();
    let shot = handle.update(cx, |_, window, cx| {
        when_capturable(window, cx, move |window, cx| {
            let reply = match window_png(window, cx, None) {
                Ok(png) => ControlReply::output(STANDARD.encode(png)),
                Err(error) => {
                    log_error("taking a screenshot of the Settings window", &error);
                    ControlReply::refused(ControlRefusal::ScreenshotFailed {})
                }
            };
            answering.answer_window_request(ask, reply);
        });
    });
    if shot.is_err() {
        client.answer_window_request(
            ask,
            ControlReply::refused(ControlRefusal::ScreenshotFailed {}),
        );
    }
}
