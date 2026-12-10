//! The helper's requests only the window answers, as this machine's daemon
//! forwards them: the app's info, quitting, the window's size and picture,
//! projects, tabs and settings. See Docs/develop/rust-helper.md.

use std::path::PathBuf;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use gpui::{App, Bounds, Global, Pixels, WindowHandle, px, size};
use multishell_daemon::control::{
    ControlRefusal, ControlReply, ControlRequest, NewTabOrder, control_id, pretty_json, wire_uuid,
};
use multishell_daemon::{Client, StatePaths, WindowAsk, WindowRequest};
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;
use uuid::Uuid;

use crate::app::log_error;
use crate::appearance::Appearance;
use crate::projects;
use crate::screenshot::{when_capturable, window_png};
use crate::tabs::PanePlace;
use crate::terminal;
use crate::theme::builtin_theme;
use crate::workspace::Workspace;
use crate::workspace_state::{change, saved_workspace};

/// What `info` names the one window by, as the Swift app named its main window.
const MAIN_WINDOW_IDENTIFIER: &str = "main";
const THEME_SETTING: &str = "themeID";

/// The workspace window, once it has opened.
pub(crate) struct MainWindow(pub(crate) WindowHandle<Workspace>);

impl Global for MainWindow {}

/// Answers each request as it comes, until the daemon goes.
pub(crate) fn answer_from(
    mut requests: UnboundedReceiver<WindowRequest>,
    client: Client,
    cx: &mut App,
) {
    cx.spawn(async move |cx| {
        while let Some(asked) = requests.recv().await {
            let client = client.clone();
            cx.update(|cx| answer(asked, client, cx));
        }
    })
    .detach();
}

fn answer(asked: WindowRequest, client: Client, cx: &mut App) {
    let ask = asked.ask;
    let reply = match asked.request {
        ControlRequest::Info {} => info(cx),
        // No agent runs in this build yet, so no quit is refused for one.
        ControlRequest::Quit { force: _ } => {
            cx.defer(|cx| cx.quit());
            ControlReply::done()
        }
        ControlRequest::ResizeWindow { width, height } => resize(width, height, cx),
        ControlRequest::Screenshot { pane } => return screenshot(pane, ask, client, cx),
        ControlRequest::NewTab { order } => new_tab(&order, cx),
        ControlRequest::SelectTab { id } => select_tab(id, cx),
        ControlRequest::WriteGlobalSetting { key, value } => write_global_setting(&key, &value, cx),
        ControlRequest::ListProjects {} => list_projects(cx),
        ControlRequest::AddProject { path } => return add_project(path, ask, client, cx),
    };
    client.answer_window_request(ask, reply);
}

/// `None` where the window has closed.
fn main_window(cx: &App) -> Option<WindowHandle<Workspace>> {
    cx.try_global::<MainWindow>().map(|main| main.0)
}

fn no_window() -> ControlReply {
    ControlReply::refused(ControlRefusal::NoWindow {})
}

fn info(cx: &mut App) -> ControlReply {
    let window = main_window(cx).and_then(|handle| {
        handle
            .update(cx, |_, window, _| WindowFacts {
                width: f64::from(f32::from(window.viewport_size().width)),
                height: f64::from(f32::from(window.viewport_size().height)),
                is_full_screen: window.is_fullscreen(),
                is_key: window.is_window_active(),
                title: window.window_title(),
            })
            .ok()
    });
    let paths = StatePaths::for_this_build();
    let path_text = |path: Option<std::path::PathBuf>| {
        path.map(|path| path.display().to_string())
            .unwrap_or_default()
    };
    let facts = AppFacts {
        pid: std::process::id(),
        socket: path_text(paths.as_ref().map(StatePaths::socket_file)),
        state_file: path_text(paths.as_ref().map(StatePaths::state_file)),
        window,
    };
    json_reply(&app_info(&facts))
}

struct AppFacts {
    pid: u32,
    socket: String,
    state_file: String,
    window: Option<WindowFacts>,
}

struct WindowFacts {
    width: f64,
    height: f64,
    is_full_screen: bool,
    is_key: bool,
    title: String,
}

/// As the Swift app's `info` printed it. GPUI says nothing of a minimized
/// window, and no alert or sheet exists yet to be presented.
fn app_info(facts: &AppFacts) -> Value {
    let windows: Vec<Value> = facts
        .window
        .iter()
        .map(|window| {
            json!({
                "height": window.height,
                "identifier": MAIN_WINDOW_IDENTIFIER,
                "isFullScreen": window.is_full_screen,
                "isKey": window.is_key,
                "isMinimized": false,
                "title": window.title,
                "width": window.width,
            })
        })
        .collect();
    json!({
        "areDebugToolsEnabled": false,
        "pid": facts.pid,
        "presented": [],
        "socket": facts.socket,
        "stateFile": facts.state_file,
        "windows": windows,
    })
}

fn json_reply(value: &Value) -> ControlReply {
    match pretty_json(value) {
        Ok(text) => ControlReply::output(text),
        Err(_) => ControlReply::refused(ControlRefusal::ReplyNotEncoded {}),
    }
}

fn resize(width: f64, height: f64, cx: &mut App) -> ControlReply {
    let Some(handle) = main_window(cx) else {
        return no_window();
    };
    handle
        .update(cx, |_, window, _| {
            if window.is_fullscreen() {
                return ControlReply::refused(ControlRefusal::WindowInFullScreen {});
            }
            window.resize(size(px(width as f32), px(height as f32)));
            ControlReply::done()
        })
        .unwrap_or_else(|_| no_window())
}

/// Replied once the window has drawn, which may be a frame later.
fn screenshot(pane: Option<Uuid>, ask: WindowAsk, client: Client, cx: &mut App) {
    let Some(handle) = main_window(cx) else {
        return client.answer_window_request(ask, no_window());
    };
    let answering = client.clone();
    let shot = handle.update(cx, |workspace, window, cx| {
        let crop = match pane {
            None => Ok(None),
            Some(id) => pane_crop(workspace.tab_area().read(cx).place_of_pane(id, cx), id),
        };
        let crop = match crop {
            Ok(crop) => crop,
            Err(refusal) => {
                return answering.answer_window_request(ask, ControlReply::refused(refusal));
            }
        };
        when_capturable(window, cx, move |window, cx| {
            let reply = match window_png(window, cx, crop) {
                Ok(png) => ControlReply::output(STANDARD.encode(png)),
                Err(error) => {
                    log_error("taking a screenshot for the helper", &error);
                    ControlReply::refused(ControlRefusal::ScreenshotFailed {})
                }
            };
            answering.answer_window_request(ask, reply);
        });
    });
    if shot.is_err() {
        client.answer_window_request(ask, no_window());
    }
}

/// A pane in a hidden tab, or one not yet drawn, has nothing to capture.
fn pane_crop(place: PanePlace, pane: Uuid) -> Result<Option<Bounds<Pixels>>, ControlRefusal> {
    match place {
        PanePlace::Nowhere => Err(ControlRefusal::NoPane { id: pane }),
        PanePlace::OffScreen | PanePlace::Shown(None) => Err(ControlRefusal::ScreenshotFailed {}),
        PanePlace::Shown(Some(bounds)) => Ok(Some(bounds)),
    }
}

/// The one worktree until projects land: the home folder the tabs open in.
fn worktree_id() -> String {
    control_id::worktree(&terminal::home_directory().display().to_string())
}

/// No agent starts in this build yet, so asking for one is refused.
fn new_tab_refusal(order: &NewTabOrder, worktree: &str) -> Option<ControlRefusal> {
    if order.worktree_id != worktree {
        return Some(ControlRefusal::NoWorktree {
            id: order.worktree_id.clone(),
        });
    }
    match (&order.agent_id, &order.task) {
        (Some(agent), _) => Some(ControlRefusal::NoAgent { id: agent.clone() }),
        (None, Some(_)) => Some(ControlRefusal::NoAgentChosen {}),
        (None, None) => None,
    }
}

fn new_tab(order: &NewTabOrder, cx: &mut App) -> ControlReply {
    if let Some(refusal) = new_tab_refusal(order, &worktree_id()) {
        return ControlReply::refused(refusal);
    }
    let Some(handle) = main_window(cx) else {
        return no_window();
    };
    let command = order.command.clone();
    let opened = handle.update(cx, |workspace, window, cx| {
        workspace
            .tab_area()
            .clone()
            .update(cx, |area, cx| area.open_tab_running(command, window, cx))
    });
    match opened {
        Ok((tab, pane)) => json_reply(&json!({
            "pane": wire_uuid::text(pane),
            "tab": wire_uuid::text(tab),
        })),
        Err(_) => no_window(),
    }
}

fn select_tab(id: Uuid, cx: &mut App) -> ControlReply {
    let Some(handle) = main_window(cx) else {
        return no_window();
    };
    let shown = handle.update(cx, |workspace, window, cx| {
        workspace
            .tab_area()
            .clone()
            .update(cx, |area, cx| area.show_tab_with_id(id, window, cx))
    });
    match shown {
        Ok(true) => ControlReply::done(),
        Ok(false) => ControlReply::refused(ControlRefusal::NoTab { id }),
        Err(_) => no_window(),
    }
}

fn list_projects(cx: &App) -> ControlReply {
    match saved_workspace(cx) {
        Some(workspace) => json_reply(&projects::project_list(workspace, cx)),
        None => json_reply(&json!([])),
    }
}

/// Replied once git has named the repository, as Swift's waited for it.
fn add_project(path: String, ask: WindowAsk, client: Client, cx: &mut App) {
    let adding = projects::add_project(PathBuf::from(&path), cx);
    cx.spawn(async move |_| {
        let reply = match adding.await {
            Some(id) => json_reply(&json!({
                "id": control_id::project(&id.display().to_string())
            })),
            None => ControlReply::refused(ControlRefusal::ProjectNotAdded { path }),
        };
        client.answer_window_request(ask, reply);
    })
    .detach();
}

/// Only the theme so far; the other settings land with the settings window.
fn write_global_setting(key: &str, value: &str, cx: &mut App) -> ControlReply {
    let theme = match theme_setting(key, value) {
        Ok(theme) => theme,
        Err(refusal) => return ControlReply::refused(refusal),
    };
    change(cx, |store| store.set_theme_id(value));
    cx.global_mut::<Appearance>().theme = theme;
    if let Some(handle) = main_window(cx) {
        let _closed = handle.update(cx, |workspace, _, cx| {
            workspace
                .tab_area()
                .clone()
                .update(cx, |area, cx| area.set_theme(theme, cx));
        });
    }
    cx.refresh_windows();
    ControlReply::done()
}

fn theme_setting(key: &str, value: &str) -> Result<&'static crate::theme::Theme, ControlRefusal> {
    if key != THEME_SETTING {
        return Err(ControlRefusal::NoSetting {
            key: key.to_owned(),
        });
    }
    builtin_theme(value).ok_or_else(|| ControlRefusal::InvalidValue {
        key: key.to_owned(),
        value: value.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use gpui::point;

    use super::*;

    fn order(worktree: &str) -> NewTabOrder {
        NewTabOrder {
            worktree_id: worktree.to_owned(),
            agent_id: None,
            task: None,
            command: None,
        }
    }

    #[test]
    fn a_new_tab_is_refused_in_another_worktree_and_for_an_agent() {
        assert_eq!(new_tab_refusal(&order("w-00000001"), "w-00000001"), None);
        assert_eq!(
            new_tab_refusal(&order("w-00000002"), "w-00000001"),
            Some(ControlRefusal::NoWorktree {
                id: "w-00000002".to_owned()
            })
        );
        let agent = NewTabOrder {
            agent_id: Some("claude".to_owned()),
            ..order("w-00000001")
        };
        assert_eq!(
            new_tab_refusal(&agent, "w-00000001"),
            Some(ControlRefusal::NoAgent {
                id: "claude".to_owned()
            })
        );
        let prompt = NewTabOrder {
            task: Some("Fix it".to_owned()),
            ..order("w-00000001")
        };
        assert_eq!(
            new_tab_refusal(&prompt, "w-00000001"),
            Some(ControlRefusal::NoAgentChosen {})
        );
    }

    #[test]
    fn a_pane_is_captured_only_where_it_is_shown_and_drawn() {
        let pane = Uuid::from_u128(7);
        let bounds = Bounds::new(point(px(1.0), px(2.0)), size(px(3.0), px(4.0)));
        assert_eq!(
            pane_crop(PanePlace::Shown(Some(bounds)), pane),
            Ok(Some(bounds))
        );
        assert_eq!(
            pane_crop(PanePlace::Nowhere, pane),
            Err(ControlRefusal::NoPane { id: pane })
        );
        for place in [PanePlace::OffScreen, PanePlace::Shown(None)] {
            assert_eq!(
                pane_crop(place, pane),
                Err(ControlRefusal::ScreenshotFailed {})
            );
        }
    }

    #[test]
    fn the_theme_takes_a_built_in_id_and_no_other_setting_is_taken() {
        assert!(theme_setting(THEME_SETTING, "multishell.light").is_ok());
        assert_eq!(
            theme_setting(THEME_SETTING, "nope").err(),
            Some(ControlRefusal::InvalidValue {
                key: THEME_SETTING.to_owned(),
                value: "nope".to_owned()
            })
        );
        assert_eq!(
            theme_setting("autoStartAgent", "true").err(),
            Some(ControlRefusal::NoSetting {
                key: "autoStartAgent".to_owned()
            })
        );
    }

    #[test]
    fn info_prints_the_swift_apps_fields_and_one_main_window() {
        let facts = AppFacts {
            pid: 42,
            socket: "/s.sock".to_owned(),
            state_file: "/state.json".to_owned(),
            window: Some(WindowFacts {
                width: 1280.0,
                height: 800.0,
                is_full_screen: false,
                is_key: true,
                title: "Multishell".to_owned(),
            }),
        };

        let text = pretty_json(&app_info(&facts)).unwrap();

        assert_eq!(
            text,
            "{\n  \"areDebugToolsEnabled\" : false,\n  \"pid\" : 42,\n  \"presented\" : [\n\n  ],\n  \
             \"socket\" : \"/s.sock\",\n  \"stateFile\" : \"/state.json\",\n  \"windows\" : [\n    \
             {\n      \"height\" : 800,\n      \"identifier\" : \"main\",\n      \
             \"isFullScreen\" : false,\n      \"isKey\" : true,\n      \"isMinimized\" : false,\n      \
             \"title\" : \"Multishell\",\n      \"width\" : 1280\n    }\n  ]\n}"
        );
    }
}
