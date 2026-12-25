//! The helper's requests about the app itself: what `info` tells, a picture of
//! its window, the views it shows, and quitting. See docs/develop/helper.md.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use gpui::{AnyWindowHandle, App, Bounds, Pixels, Window};
use multishell_core::shared::id::PaneId;
use multishell_daemon::StatePaths;
use multishell_daemon::control::{ControlRefusal, ControlReply, ControlView, ProjectControlId};
use multishell_platform::{is_minimized, when_capturable};
use serde_json::{Value, json};
use uuid::Uuid;

use super::pending_answer::PendingAnswer;
use super::{board_requests, json_reply, settings_requests};
use crate::agent_launch;
use crate::app::log_error;
use crate::debug_tools::are_debug_tools_on;
use crate::presentations::{Presentation, dismiss_topmost, presented};
use crate::prompts;
use crate::quitting;
use crate::screenshot::window_png;
use crate::settings;
use crate::tabs::PanePlace;
use crate::workspace::{Workspace, workspace_window};
use crate::workspace_state::saved_workspace;

/// What `info` names the windows by. A script may know them, so neither is renamed.
const MAIN_WINDOW_IDENTIFIER: &str = "main";
const SETTINGS_WINDOW_IDENTIFIER: &str = "settings";

pub(super) fn info(cx: &mut App) -> ControlReply {
    let main = workspace_window(cx).map(|handle| (MAIN_WINDOW_IDENTIFIER, handle.into()));
    let settings = settings::window_handle(cx).map(|handle| (SETTINGS_WINDOW_IDENTIFIER, handle));
    let windows = [main, settings]
        .into_iter()
        .flatten()
        .filter_map(|(identifier, handle)| window_facts(identifier, handle, cx))
        .collect();
    let paths = StatePaths::for_this_build();
    let path_text = |path: Option<std::path::PathBuf>| {
        path.map(|path| path.display().to_string())
            .unwrap_or_default()
    };
    let facts = AppFacts {
        are_debug_tools_on: are_debug_tools_on(cx),
        pid: std::process::id(),
        socket: path_text(paths.as_ref().map(StatePaths::socket_file)),
        state_file: path_text(paths.as_ref().map(StatePaths::state_file)),
        windows,
        presented: presented(cx),
    };
    json_reply(&app_info(&facts))
}

/// `None` where the window has closed.
fn window_facts(
    identifier: &'static str,
    handle: AnyWindowHandle,
    cx: &mut App,
) -> Option<WindowFacts> {
    handle
        .update(cx, |root, window, cx| WindowFacts {
            identifier,
            width: f64::from(f32::from(window.viewport_size().width)),
            height: f64::from(f32::from(window.viewport_size().height)),
            is_full_screen: window.is_fullscreen(),
            is_key: window.is_window_active(),
            is_minimized: is_minimized(window, cx),
            title: window.window_title(),
            sheet: prompts::title_over(handle.window_id(), cx).or_else(|| {
                let workspace = root.downcast::<Workspace>().ok()?;
                workspace.read(cx).sheet_title().map(str::to_owned)
            }),
        })
        .ok()
}

struct AppFacts {
    are_debug_tools_on: bool,
    pid: u32,
    socket: String,
    state_file: String,
    windows: Vec<WindowFacts>,
    presented: Vec<Presentation>,
}

struct WindowFacts {
    identifier: &'static str,
    width: f64,
    height: f64,
    is_full_screen: bool,
    is_key: bool,
    is_minimized: bool,
    title: String,
    /// The title of the sheet, alert or question over it.
    sheet: Option<String>,
}

/// What `info` prints.
fn app_info(facts: &AppFacts) -> Value {
    let windows: Vec<Value> = facts
        .windows
        .iter()
        .map(|window| {
            let mut entry = json!({
                "height": window.height,
                "identifier": window.identifier,
                "isFullScreen": window.is_full_screen,
                "isKey": window.is_key,
                "isMinimized": window.is_minimized,
                "title": window.title,
                "width": window.width,
            });
            if let Some(sheet) = &window.sheet {
                entry["sheet"] = json!(sheet);
            }
            entry
        })
        .collect();
    let presented: Vec<Value> = facts.presented.iter().map(Presentation::json).collect();
    json!({
        "areDebugToolsEnabled": facts.are_debug_tools_on,
        "pid": facts.pid,
        "presented": presented,
        "socket": facts.socket,
        "stateFile": facts.state_file,
        "windows": windows,
    })
}

pub(super) fn dismiss_presentation(cx: &mut App) -> ControlReply {
    match dismiss_topmost(cx) {
        Some(dismissed) => json_reply(&dismissed.json()),
        None => ControlReply::refused(ControlRefusal::NothingPresented {}),
    }
}

/// Replied once the window has drawn, which may be a frame later.
pub(super) fn screenshot(pane: Option<Uuid>, pending: PendingAnswer, cx: &mut App) {
    let Some(handle) = workspace_window(cx) else {
        return pending.refuse(ControlRefusal::NoWindow {});
    };
    let _window_closed = handle.update(cx, |workspace, window, cx| {
        let crop = match pane {
            None => Ok(None),
            Some(id) => pane_crop(workspace, id, cx),
        };
        let crop = match crop {
            Ok(crop) => crop,
            Err(refusal) => {
                return pending.refuse(refusal);
            }
        };
        when_capturable(window, log_error, cx, move |window, cx| {
            pending.answer(png_reply(window, crop, cx));
        });
    });
}

/// All of `window`, or only `crop` of it.
pub(super) fn png_reply(
    window: &mut Window,
    crop: Option<Bounds<Pixels>>,
    cx: &mut App,
) -> ControlReply {
    match window_png(window, cx, crop) {
        Ok(png) => ControlReply::output(STANDARD.encode(png)),
        Err(error) => {
            log_error("taking a screenshot for the helper", &error);
            ControlReply::refused(ControlRefusal::ScreenshotFailed {})
        }
    }
}

/// A pane with no shell yet, in a hidden tab or not yet drawn has nothing to capture.
fn pane_crop(
    workspace: &Workspace,
    pane: Uuid,
    cx: &App,
) -> Result<Option<Bounds<Pixels>>, ControlRefusal> {
    let panes = workspace.panes().read(cx);
    let has_shell = panes.has_shell(PaneId::from_uuid(pane));
    match workspace.place_of_pane(PaneId::from_uuid(pane), cx) {
        PanePlace::Nowhere => Err(ControlRefusal::NoPane { id: pane }),
        _ if !has_shell => Err(ControlRefusal::PaneNotLive { id: pane }),
        PanePlace::OffScreen | PanePlace::Shown(None) => Err(ControlRefusal::ScreenshotFailed {}),
        PanePlace::Shown(Some(bounds)) => Ok(Some(bounds)),
    }
}

/// Refused over a working agent unless forced, rather than asked: a dialog
/// nobody at the command line sees would stand until someone clicks it.
pub(super) fn quit(force: bool, cx: &mut App) -> ControlReply {
    let sessions: Vec<_> = saved_workspace(cx)
        .map(|workspace| {
            let ended = workspace.sessions.iter();
            ended
                .filter(|session| quitting::is_ended_by_quitting(session, workspace))
                .map(|session| session.id)
                .collect()
        })
        .unwrap_or_default();
    if !force && agent_launch::is_agent_working_in(&sessions, cx) {
        return ControlReply::refused(ControlRefusal::AgentWorking {});
    }
    cx.defer(multishell_platform::quit);
    ControlReply::done()
}

/// The board and its terminals live in the workspace window; Settings is a window of its own.
pub(super) fn show_view(
    view: ControlView,
    project: Option<&ProjectControlId>,
    is_shown: bool,
    cx: &mut App,
) -> ControlReply {
    match view {
        ControlView::AgentBoard => board_requests::show_board(is_shown, cx),
        ControlView::AllTerminals => board_requests::show_all_terminals(is_shown, cx),
        ControlView::Settings => settings_requests::show_settings(is_shown, cx),
        ControlView::ProjectSettings => {
            settings_requests::show_project_settings(is_shown, project, cx).into()
        }
    }
}

#[cfg(test)]
mod tests {
    use multishell_daemon::SessionSummary;
    use multishell_daemon::control::pretty_json;

    use super::*;
    use crate::debug_tools::set_debug_tools_on;
    use crate::window_requests::tests::{
        TwoPanes, a_pane_in_each_worktree, a_pane_in_each_worktree_on,
    };
    use crate::workspace::tests::{store_with_one_project, window_over};

    #[test]
    fn info_and_the_menus_tick_both_say_whether_the_debug_tools_are_on() {
        let (_folder, store) = store_with_one_project();
        let (cx, window) = window_over(store);
        cx.update(crate::menus::init);
        cx.run_until_parked();

        for is_on in [true, false] {
            cx.update(|cx| set_debug_tools_on(is_on, cx));
            cx.run_until_parked();
            let (told, ticked) = cx.update(|cx| {
                let told: Value = serde_json::from_str(&info(cx).output.unwrap()).unwrap();
                let facts = window.update(cx, |workspace, window, cx| {
                    crate::menus::MenuFacts::of(workspace, window, cx)
                });
                let items = crate::menus::listed_items(&facts.unwrap());
                let path = ["View", "Enable Debug Tools"].map(str::to_owned);
                let item = crate::menus::menu_item_at(&path, &items).unwrap();
                (told["areDebugToolsEnabled"].clone(), item.is_checked)
            });
            assert_eq!(told, json!(is_on));
            assert_eq!(ticked, is_on);
        }
    }

    fn crop(opened: &mut TwoPanes, pane: Uuid) -> Result<Option<Bounds<Pixels>>, ControlRefusal> {
        opened
            .window
            .update(&mut opened.cx, |workspace, _, cx| {
                pane_crop(workspace, pane, cx)
            })
            .unwrap()
    }

    #[test]
    fn a_pane_is_captured_only_where_its_shell_has_started_and_it_is_drawn() {
        let mut opened = a_pane_in_each_worktree();
        let panes = [opened.in_view, opened.out_of_view];
        let missing = Uuid::from_u128(7);

        assert_eq!(
            crop(&mut opened, missing),
            Err(ControlRefusal::NoPane { id: missing })
        );
        for pane in panes.map(PaneId::uuid) {
            assert_eq!(
                crop(&mut opened, pane),
                Err(ControlRefusal::PaneNotLive { id: pane })
            );
        }

        for pane in panes {
            opened.start_a_shell_in(pane, &SessionSummary::default());
        }
        let [in_view, out_of_view] = panes.map(|pane| crop(&mut opened, pane.uuid()));
        assert!(matches!(in_view, Ok(Some(_))), "{in_view:?}");
        assert_eq!(out_of_view, Err(ControlRefusal::ScreenshotFailed {}));
    }

    #[test]
    fn a_quit_is_refused_over_an_agent_working_here_and_not_over_a_hosts_which_outlives_the_app() {
        for (host, refusal) in [
            (None, Some(ControlRefusal::AgentWorking {})),
            (Some("build-box"), None),
        ] {
            let mut opened = a_pane_in_each_worktree_on(host);
            let working = SessionSummary {
                agent: Some("claude".to_owned()),
                is_agent_working: true,
                ..SessionSummary::default()
            };
            opened.start_a_shell_in(opened.in_view, &working);

            let reply = opened.cx.update(|cx| quit(false, cx));

            assert_eq!(reply.refusal, refusal, "{host:?}");
        }
    }

    #[test]
    fn info_lists_the_settings_window_beside_the_main_one_and_says_which_is_minimized() {
        let (_folder, store) = store_with_one_project();
        let (cx, window) = window_over(store);
        cx.update(|cx| {
            settings::show(None, cx);
            multishell_platform::minimize_for_test(window.into(), cx);
        });
        cx.run_until_parked();

        let told: Value = serde_json::from_str(&cx.update(info).output.unwrap()).unwrap();

        let windows: Vec<(&str, bool)> = told["windows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|it| {
                let identifier = it["identifier"].as_str().unwrap();
                (identifier, it["isMinimized"].as_bool().unwrap())
            })
            .collect();
        assert_eq!(windows, [("main", true), ("settings", false)]);
    }

    #[test]
    fn info_prints_the_apps_facts_and_one_main_window() {
        let facts = AppFacts {
            are_debug_tools_on: true,
            pid: 42,
            socket: "/s.sock".to_owned(),
            state_file: "/state.json".to_owned(),
            windows: vec![WindowFacts {
                identifier: MAIN_WINDOW_IDENTIFIER,
                width: 1280.0,
                height: 800.0,
                is_full_screen: false,
                is_key: true,
                is_minimized: false,
                title: "Multishell".to_owned(),
                sheet: None,
            }],
            presented: Vec::new(),
        };

        let text = pretty_json(&app_info(&facts)).unwrap();

        assert_eq!(
            text,
            "{\n  \"areDebugToolsEnabled\" : true,\n  \"pid\" : 42,\n  \"presented\" : [\n\n  ],\n  \
             \"socket\" : \"/s.sock\",\n  \"stateFile\" : \"/state.json\",\n  \"windows\" : [\n    \
             {\n      \"height\" : 800,\n      \"identifier\" : \"main\",\n      \
             \"isFullScreen\" : false,\n      \"isKey\" : true,\n      \"isMinimized\" : false,\n      \
             \"title\" : \"Multishell\",\n      \"width\" : 1280\n    }\n  ]\n}"
        );
    }
}
