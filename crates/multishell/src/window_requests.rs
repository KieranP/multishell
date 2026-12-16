//! The helper's requests only the window answers, as this machine's daemon
//! forwards them: the app's info, quitting, the window's size and picture,
//! projects, worktrees, tabs and settings. See Docs/develop/rust-helper.md.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use gpui::{AnyWindowHandle, App, Bounds, Global, Pixels, WindowHandle};
use multishell_core::model::project::HostName;
use multishell_core::model::workspace::Workspace as SavedWorkspace;
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::control::{
    ControlRefusal, ControlReply, ControlRequest, ControlView, NewTabOrder, NewWorktreeOrder,
    ProjectReference, WorktreeRemovalOrder, WorktreeUpdateOrder, control_id, pretty_json,
    wire_uuid,
};
use multishell_daemon::worktrees::BaseUpdateOutcome;
use multishell_daemon::{
    BranchDeletion, Client, PullRequestPageParts, StatePaths, WindowAsk, WindowRequest,
};
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;
use uuid::Uuid;

use crate::agent_launch::{self, FirstTab};
use crate::alert_words::AlertWords;
use crate::alerts::outcome_or_newest_alert;
use crate::app::log_error;
use crate::appearance::Appearance;
use crate::debug_tools::{are_debug_tools_on, set_debug_tools_on};
use crate::git_state;
use crate::hosts::Hosts;
use crate::platform::is_minimized;
use crate::presentations::{Presentation, dismiss_topmost, presented};
use crate::project_actions::RunConsent;
use crate::projects;
use crate::screenshot::{when_capturable, window_png};
use crate::services;
use crate::settings;
use crate::shared_settings::turned_to_selected_worktree;
use crate::tabs::PanePlace;
use crate::workspace::{Shown, Workspace, worktree_in_view};
use crate::workspace_state::{change, saved_workspace};
use crate::worktrees::{
    self, CreatedWorktree, CreationFailure, EndedUpdate, NewWorktree, RemovalFailure, RemovalOrder,
    WorktreeTabs,
};

mod action_requests;
mod board_requests;
mod debug_requests;
mod file_tab_find_requests;
mod file_tab_requests;
mod files_requests;
mod handoff_requests;
mod main_window_requests;
mod main_window_state;
mod menu_requests;
mod pane_description;
mod pane_find_requests;
mod pane_requests;
mod pane_terminal_requests;
mod project_requests;
mod project_settings_requests;
mod review_requests;
mod service_requests;
mod shell_start;
mod state_clearing_requests;
mod switcher_requests;
mod tab_descriptions;

use shell_start::{OpenedPane, answer_once_shell_is_up};

/// What `info` names the windows by, as the Swift app did.
const MAIN_WINDOW_IDENTIFIER: &str = "main";
const SETTINGS_WINDOW_IDENTIFIER: &str = "com_apple_SwiftUI_Settings_window";

/// The workspace window, once it has opened.
pub(crate) struct MainWindow(pub(crate) WindowHandle<Workspace>);

impl Global for MainWindow {}

/// Answers each request as it comes, until the daemon goes. `host` is the
/// daemon's, `None` for this machine's.
pub(crate) fn answer_from(
    mut requests: UnboundedReceiver<WindowRequest>,
    client: Client,
    host: Option<&str>,
    cx: &mut App,
) {
    let host = host.map(str::to_owned);
    cx.spawn(async move |cx| {
        while let Some(asked) = requests.recv().await {
            let client = client.clone();
            cx.update(|cx| answer(asked, client, host.clone(), cx));
        }
    })
    .detach();
}

fn answer(asked: WindowRequest, client: Client, asking_host: Option<HostName>, cx: &mut App) {
    let ask = asked.ask;
    let asked_withdrawn = asked.withdrawn();
    let is_withdrawn = asked.withdrawal_check();
    let reply = match asked.request {
        ControlRequest::Info {} => info(cx),
        ControlRequest::BringForward {} => main_window_requests::bring_forward(cx),
        ControlRequest::Quit { force } => quit(force, cx),
        ControlRequest::ResizeWindow { width, height } => {
            main_window_requests::resize_window(width, height, cx)
        }
        ControlRequest::SetFullScreen { on } => main_window_requests::set_full_screen(on, cx),
        ControlRequest::SetPanelWidth { panel, width } => {
            main_window_requests::set_panel_width(panel, width, cx)
        }
        ControlRequest::Screenshot { pane } => return screenshot(pane, ask, client, cx),
        ControlRequest::NewTab { order } => {
            return answer_once_shell_is_up(new_tab(&order, cx), ask, client, cx);
        }
        ControlRequest::SelectTab { id } => select_tab(id, cx),
        ControlRequest::ListTabs { worktree } => {
            tab_descriptions::list_tabs(worktree.as_deref(), cx)
        }
        ControlRequest::DescribeTab { id } => tab_descriptions::show_tab(id, cx),
        ControlRequest::RenameTab { id, title } => {
            pane_requests::rename_tab(id, title.as_deref(), cx)
        }
        ControlRequest::DescribePane { id } => pane_description::show_pane(id, cx),
        ControlRequest::FindInPane { id, action } => {
            return pane_find_requests::find_in_pane(id, &action, ask, client, cx);
        }
        ControlRequest::TypeIntoPane {
            id,
            text,
            pressing_return,
        } => pane_terminal_requests::type_into_pane(id, &text, pressing_return, cx),
        ControlRequest::PasteIntoPane { id, text } => {
            pane_terminal_requests::paste_into_pane(id, &text, cx)
        }
        ControlRequest::PressKeys { id, keys } => pane_terminal_requests::press_keys(id, &keys, cx),
        ControlRequest::ReadPane {
            id,
            including_scrollback,
        } => pane_terminal_requests::read_pane(id, including_scrollback, cx),
        ControlRequest::ClearPaneState { id } => {
            return state_clearing_requests::clear_pane_state(id, ask, client, cx);
        }
        ControlRequest::ClearTabState { id } => {
            return state_clearing_requests::clear_tab_state(id, ask, client, cx);
        }
        ControlRequest::ClearWorktreeState { id } => {
            return state_clearing_requests::clear_worktree_state(&id, ask, client, cx);
        }
        ControlRequest::ReadGlobalSettings { key } => read_global_settings(key.as_deref(), cx),
        ControlRequest::WriteGlobalSetting { key, value } => write_global_setting(&key, &value, cx),
        ControlRequest::ReadProjectSettings { project, key } => {
            project_settings_requests::read(&project, key.as_deref(), cx)
        }
        ControlRequest::WriteProjectSetting {
            project,
            key,
            value,
        } => project_settings_requests::write(&project, &key, &value, cx),
        ControlRequest::ListProjects {} => list_projects(cx),
        ControlRequest::AddProject { path, host } => {
            return add_project(path, host.or(asking_host), ask, client, cx);
        }
        ControlRequest::RemoveProject { id, force } => {
            project_requests::remove_project(&id, force, cx)
        }
        ControlRequest::MoveProject {
            id,
            placement,
            anchor,
        } => project_requests::move_project(&id, placement, &anchor, cx),
        ControlRequest::SetProjectExpanded { id, expanded } => {
            project_requests::set_expanded(&id, expanded, cx)
        }
        ControlRequest::SetHiddenSectionExpanded { id, expanded } => {
            project_requests::set_hidden_section_expanded(&id, expanded, cx)
        }
        ControlRequest::RefreshProject { id } => {
            return project_requests::refresh_project(id, ask, client, cx);
        }
        ControlRequest::ListSidebar {} => project_requests::list_sidebar(cx),
        ControlRequest::FilterSidebar { text } => project_requests::filter_sidebar(&text, cx),
        ControlRequest::FetchProject { id } => {
            return project_requests::fetch_project(&id, ask, client, cx);
        }
        ControlRequest::ListWorktrees { project } => list_worktrees(project.as_deref(), cx),
        ControlRequest::NewWorktree { order } => {
            return new_worktree(order, asked_withdrawn, ask, client, cx);
        }
        ControlRequest::RemoveWorktree { order } => {
            return remove_worktree(order, ask, client, cx);
        }
        ControlRequest::UpdateWorktree { order } => {
            return update_worktree(order, is_withdrawn, ask, client, cx);
        }
        ControlRequest::DescribeWorktree { id } => return describe_worktree(id, ask, client, cx),
        ControlRequest::RenameWorktree { id, name } => rename_worktree(&id, name.as_deref(), cx),
        ControlRequest::AutoRenameWorktree { id } => auto_rename_worktree(&id, cx),
        ControlRequest::SelectWorktree { id } => select_worktree(&id, cx),
        ControlRequest::SetWorktreeHidden { id, hidden } => set_worktree_hidden(&id, hidden, cx),
        ControlRequest::ListActions { worktree } => action_requests::list_actions(&worktree, cx),
        ControlRequest::RunAction {
            worktree,
            name,
            restart,
            force,
        } => {
            let consent = RunConsent {
                restart,
                over_working_agent: force,
            };
            action_requests::run_action(&worktree, &name, consent, cx)
        }
        ControlRequest::SplitPane { order } => {
            let split = pane_requests::split_pane(&order, cx);
            return answer_once_shell_is_up(split, ask, client, cx);
        }
        ControlRequest::SelectPane { id } => pane_requests::select_pane(id, cx),
        ControlRequest::ClosePane { id, force } => pane_requests::close_pane(id, force, cx),
        ControlRequest::CloseTab { id, force } => pane_requests::close_tab(id, force, cx),
        ControlRequest::MoveTab {
            id,
            placement,
            anchor,
        } => pane_requests::move_tab(id, placement, anchor, cx),
        ControlRequest::MoveTabToNewGroup { id } => pane_requests::move_tab_to_new_group(id, cx),
        ControlRequest::MoveTabToWorktree { id, worktree } => {
            pane_requests::move_tab_to_worktree(id, &worktree, cx)
        }
        ControlRequest::ResizeGroups { worktree, shares } => {
            pane_requests::resize_groups(&worktree, &shares, cx)
        }
        ControlRequest::ResizeSplit { tab, path, shares } => {
            pane_requests::resize_split(tab, &path, &shares, cx)
        }
        ControlRequest::OpenAllChangesTab { worktree } => {
            file_tab_requests::open_all_changes_tab(&worktree, cx)
        }
        ControlRequest::OpenFileTab { worktree, path } => {
            return file_tab_requests::open_file_tab(worktree, path, ask, client, cx);
        }
        ControlRequest::StepToChange { tab, direction } => {
            file_tab_requests::step_to_change(tab, direction, cx)
        }
        ControlRequest::FindInFileTab { id, action } => {
            file_tab_find_requests::find_in_file_tab(id, &action, cx)
        }
        ControlRequest::ListBoard {} => board_requests::list_board(cx),
        ControlRequest::SetDebugTools { enabled } => {
            set_debug_tools_on(enabled, cx);
            ControlReply::done()
        }
        ControlRequest::SetDebugInfo { shown } => debug_requests::show_info(shown, cx),
        ControlRequest::DebugSamples { last } => debug_requests::samples(last, cx),
        ControlRequest::DebugSummary { last } => debug_requests::summary(last, cx),
        ControlRequest::DebugMemory {} => debug_requests::memory(cx),
        ControlRequest::DebugGitRuns { last } => debug_requests::runs(last, cx),
        ControlRequest::DebugLog { seconds } => debug_requests::log(seconds),
        ControlRequest::MarkDebugSample { name } => debug_requests::mark(name, cx),
        ControlRequest::DebugNotifications {} => board_requests::debug_notifications(cx),
        ControlRequest::ReportPaneState { report } => {
            return board_requests::report_pane_state(*report, ask, client, cx);
        }
        ControlRequest::ShowView { view, project } => show_view(view, project.as_deref(), true, cx),
        ControlRequest::HideView { view } => show_view(view, None, false, cx),
        ControlRequest::ShowServicePage { page, worktree } => {
            service_requests::show_page(page, worktree.as_deref(), cx)
        }
        ControlRequest::StandInServices { json } => {
            return service_requests::stand_in(json.as_deref(), ask, client, cx);
        }
        ControlRequest::ShowSettingsPage {
            page,
            is_in_project,
            project,
        } => settings::show_page(page, is_in_project, project.as_deref(), cx),
        ControlRequest::SettingsScreenshot {} => return settings::screenshot(ask, client, cx),
        ControlRequest::ListFiles {} => files_requests::list_files(cx),
        ControlRequest::FilterFiles { text } => files_requests::filter_files(&text, cx),
        ControlRequest::SetFilesFolderExpanded { path, expanded } => {
            files_requests::set_folder_expanded(&path, expanded, cx)
        }
        ControlRequest::SearchFiles { query } => {
            return files_requests::search_files(query, ask, client, cx);
        }
        ControlRequest::ListReviewComments { worktree } => {
            review_requests::list_comments(worktree.as_deref(), cx)
        }
        ControlRequest::AddReviewComment { order } => {
            return review_requests::add_comment(order, ask, client, cx);
        }
        ControlRequest::SendReview { worktree, to } => {
            return review_requests::send_review(worktree, to, ask, client, cx);
        }
        ControlRequest::SendPullRequestFeedback {
            worktree,
            to,
            includes_checks,
            includes_threads,
        } => {
            let parts = PullRequestPageParts {
                checks: includes_checks,
                threads: includes_threads,
            };
            return handoff_requests::send_pull_request_feedback(
                worktree,
                to,
                parts,
                asked_withdrawn,
                ask,
                client,
                cx,
            );
        }
        ControlRequest::SendCiFailures { worktree, to } => {
            return handoff_requests::send_ci_failures(
                worktree,
                to,
                asked_withdrawn,
                ask,
                client,
                cx,
            );
        }
        ControlRequest::ClearReviewComments {
            worktree,
            sent_only,
        } => review_requests::clear_comments(worktree.as_deref(), sent_only, cx),
        ControlRequest::ListMenuItems {} => menu_requests::list_menu_items(cx),
        ControlRequest::PerformMenuItem { path } => menu_requests::perform_menu_item(&path, cx),
        ControlRequest::QuickSwitcher { order } => {
            return switcher_requests::quick_switcher(order, ask, client, cx);
        }
        ControlRequest::DismissPresentation {} => dismiss_presentation(cx),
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
    let main = main_window(cx).map(|handle| (MAIN_WINDOW_IDENTIFIER, handle.into()));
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
        .update(cx, |_, window, cx| WindowFacts {
            identifier,
            width: f64::from(f32::from(window.viewport_size().width)),
            height: f64::from(f32::from(window.viewport_size().height)),
            is_full_screen: window.is_fullscreen(),
            is_key: window.is_window_active(),
            is_minimized: is_minimized(window, cx),
            title: window.window_title(),
        })
        .ok()
}

fn dismiss_presentation(cx: &mut App) -> ControlReply {
    match dismiss_topmost(cx) {
        Some(dismissed) => json_reply(&dismissed.json()),
        None => ControlReply::refused(ControlRefusal::NothingPresented {}),
    }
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
}

/// As the Swift app's `info` printed it.
fn app_info(facts: &AppFacts) -> Value {
    let windows: Vec<Value> = facts
        .windows
        .iter()
        .map(|window| {
            json!({
                "height": window.height,
                "identifier": window.identifier,
                "isFullScreen": window.is_full_screen,
                "isKey": window.is_key,
                "isMinimized": window.is_minimized,
                "title": window.title,
                "width": window.width,
            })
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

fn json_reply(value: &Value) -> ControlReply {
    match pretty_json(value) {
        Ok(text) => ControlReply::output(text),
        Err(_) => ControlReply::refused(ControlRefusal::ReplyNotEncoded {}),
    }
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
            Some(id) => pane_crop(workspace.place_of_pane(id, cx), id),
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

/// Refused over a working agent unless forced, rather than asked: a dialog
/// nobody at the command line sees would stand until someone clicks it.
fn quit(force: bool, cx: &mut App) -> ControlReply {
    let sessions: Vec<_> = saved_workspace(cx)
        .map(|workspace| workspace.sessions.iter().map(|it| it.id).collect())
        .unwrap_or_default();
    if !force && agent_launch::is_agent_working_in(&sessions, cx) {
        return ControlReply::refused(ControlRefusal::AgentWorking {});
    }
    cx.defer(|cx| cx.quit());
    ControlReply::done()
}

/// The agent a new tab or pane starts: a command wins over an agent; an agent
/// named or a task alone starts one.
fn requested_agent(
    has_command: bool,
    agent_id: Option<&str>,
    task: Option<&str>,
    worktree: &Path,
    cx: &App,
) -> Result<Option<String>, ControlRefusal> {
    if has_command {
        return Ok(None);
    }
    agent_launch::agent_to_start(
        agent_id,
        task,
        agent_launch::preferred_agent(worktree, cx).as_deref(),
        agent_launch::agents_of_worktree(worktree, cx),
    )
}

/// In its worktree's tabs, which need not be the ones shown.
fn new_tab(order: &NewTabOrder, cx: &mut App) -> Result<OpenedPane, ControlReply> {
    let worktree = match ready_worktree(&order.worktree_id, cx) {
        Ok(worktree) => worktree,
        Err(refusal) => return Err(ControlReply::refused(refusal)),
    };
    let agent = match requested_agent(
        order.command.is_some(),
        order.agent_id.as_deref(),
        order.task.as_deref(),
        &worktree,
        cx,
    ) {
        Ok(agent) => agent,
        Err(refusal) => return Err(ControlReply::refused(refusal)),
    };
    let Some(handle) = main_window(cx) else {
        return Err(no_window());
    };
    let command = order.command.clone();
    let task = order.task.clone();
    let open = |cx: &mut App| {
        handle.update(cx, |workspace, _, cx| {
            workspace.tab_area_of(&worktree, cx)?;
            match &agent {
                Some(agent) => {
                    agent_launch::open_agent_tab(&worktree, None, agent, task.as_deref(), cx)
                }
                None => change(cx, |store| store.open_tab(&worktree, None, command)).flatten(),
            }
        })
    };
    match unless_alerted(open, cx).map_err(ControlReply::refused)? {
        Ok(Some(tab)) => Ok(OpenedPane {
            pane: tab.focused_session_id,
            printed: json!({
                "pane": wire_uuid::text(tab.focused_session_id.uuid()),
                "tab": wire_uuid::text(tab.id.uuid()),
            }),
        }),
        Ok(None) => Err(ControlReply::refused(ControlRefusal::NoWorktree {
            id: order.worktree_id.clone(),
        })),
        Err(_) => Err(no_window()),
    }
}

fn shown_reply(shown: Shown, gone: ControlRefusal) -> ControlReply {
    match shown {
        Shown::InView => ControlReply::done(),
        Shown::Gone => ControlReply::refused(gone),
        Shown::FolderRefused(words) => ControlReply::refused(alert_answer(words)),
    }
}

fn not_ready(worktree: &Path) -> ControlRefusal {
    ControlRefusal::WorktreeNotReady {
        id: control_id::worktree(&worktree.display().to_string()),
    }
}

/// What a click would raise an alert over, answered in its words and none raised.
fn alert_answer(AlertWords { title, message }: AlertWords) -> ControlRefusal {
    ControlRefusal::Alert { title, message }
}

/// An alert `act` raises at once answers its request instead.
fn unless_alerted<T>(act: impl FnOnce(&mut App) -> T, cx: &mut App) -> Result<T, ControlRefusal> {
    outcome_or_newest_alert(act, cx).map_err(alert_answer)
}

fn reply_unless_alerted(act: impl FnOnce(&mut App) -> ControlReply, cx: &mut App) -> ControlReply {
    unless_alerted(act, cx).unwrap_or_else(ControlReply::refused)
}

fn select_tab(id: Uuid, cx: &mut App) -> ControlReply {
    let Some(handle) = main_window(cx) else {
        return no_window();
    };
    let select = |cx: &mut App| match handle.update(cx, |it, _, cx| it.show_tab(id, cx)) {
        Ok(shown) => shown_reply(shown, ControlRefusal::NoTab { id }),
        Err(_) => no_window(),
    };
    reply_unless_alerted(select, cx)
}

fn list_projects(cx: &App) -> ControlReply {
    match saved_workspace(cx) {
        Some(workspace) => json_reply(&projects::project_list(workspace, cx)),
        None => json_reply(&json!([])),
    }
}

/// Replied once git has named the repository, as Swift's waited for it.
/// On the host the request names, else the host of the helper that asked.
fn add_project(path: String, host: Option<HostName>, ask: WindowAsk, client: Client, cx: &mut App) {
    let adding = projects::add_project(PathBuf::from(&path), host, cx);
    cx.spawn(async move |_| {
        let reply = match adding.await {
            Ok(id) => json_reply(&json!({
                "id": control_id::project(&id.display().to_string())
            })),
            Err(_) => ControlReply::refused(ControlRefusal::ProjectNotAdded { path }),
        };
        client.answer_window_request(ask, reply);
    })
    .detach();
}

/// The worktree the helper names, refused where it is mid-stage or its folder
/// is not there.
fn ready_worktree(id: &str, cx: &mut App) -> Result<PathBuf, ControlRefusal> {
    let worktree = saved_workspace(cx)
        .and_then(|workspace| worktrees::worktree_with_control_id(workspace, id))
        .map(|worktree| worktree.id().clone())
        .ok_or_else(|| ControlRefusal::NoWorktree { id: id.to_owned() })?;
    if worktrees::stage_of(&worktree, cx).is_some() {
        return Err(ControlRefusal::WorktreeNotReady { id: id.to_owned() });
    }
    match worktrees::folder_refusal(&worktree, cx) {
        Some(words) => Err(alert_answer(words)),
        None => Ok(worktree),
    }
}

fn worktree_tabs(cx: &App) -> HashMap<PathBuf, WorktreeTabs> {
    main_window(cx)
        .and_then(|handle| handle.read(cx).ok())
        .map(|workspace| workspace.worktree_tabs(cx))
        .unwrap_or_default()
}

fn list_worktrees(project: Option<&str>, cx: &App) -> ControlReply {
    let Some(workspace) = saved_workspace(cx) else {
        return json_reply(&json!([]));
    };
    let project = match project {
        None => None,
        Some(id) => match project_with_control_id(workspace, id) {
            Some(project) => Some(project),
            None => return ControlReply::refused(ControlRefusal::NoProject { id: id.to_owned() }),
        },
    };
    let tabs = worktree_tabs(cx);
    let entries: Vec<Value> = workspace
        .worktrees
        .iter()
        .filter(|worktree| project.is_none_or(|project| worktree.project_id == *project))
        .map(|worktree| {
            let id = worktree.id();
            let is_busy = worktrees::stage_of(id, cx).is_some();
            let tabs = tabs.get(id).copied().unwrap_or_default();
            worktrees::worktree_entry(workspace, worktree, tabs, is_busy)
        })
        .collect();
    json_reply(&Value::Array(entries))
}

pub(crate) fn project_with_control_id<'a>(
    workspace: &'a SavedWorkspace,
    id: &str,
) -> Option<&'a PathBuf> {
    workspace
        .projects
        .iter()
        .map(|project| project.id())
        .find(|project| control_id::project(&project.display().to_string()) == id)
}

/// The project a worktree or project folder holding `directory` belongs to.
fn project_holding(workspace: &SavedWorkspace, directory: &Path) -> Option<PathBuf> {
    let by_worktree = workspace
        .worktrees
        .iter()
        .filter(|worktree| directory.starts_with(worktree.folder()))
        .max_by_key(|worktree| worktree.folder().as_os_str().len())
        .map(|worktree| worktree.project_id.clone());
    by_worktree.or_else(|| {
        workspace
            .projects
            .iter()
            .find(|project| directory.starts_with(project.folder()))
            .map(|project| project.id().clone())
    })
}

fn new_worktree_project(reference: &ProjectReference, cx: &App) -> Result<PathBuf, ControlRefusal> {
    match reference {
        ProjectReference::Id { id } => project_requests::named_project(id, cx),
        ProjectReference::Holding { directory } => saved_workspace(cx)
            .and_then(|workspace| project_holding(workspace, Path::new(directory)))
            .ok_or_else(|| ControlRefusal::NoProjectHolding {
                path: directory.clone(),
            }),
    }
}

/// The first tab's agent, the project's own where a task comes alone.
fn first_tab(
    order: &NewWorktreeOrder,
    project: &Path,
    cx: &App,
) -> Result<FirstTab, ControlRefusal> {
    let preferred = saved_workspace(cx)
        .and_then(|workspace| workspace.effective_agent_id(workspace.project(project)?))
        .map(str::to_owned);
    let host = crate::hosts::host_of_project(project, cx);
    let agent = agent_launch::agent_to_start(
        order.agent_id.as_deref(),
        order.task.as_deref(),
        preferred.as_deref(),
        agent_launch::known_agents(host.as_deref(), cx),
    )?;
    Ok(match agent {
        Some(id) => FirstTab::Agent {
            id,
            task: order.task.clone(),
        },
        None => FirstTab::BySettings,
    })
}

/// Replied once git has made it; the post-create hook runs on in the pane.
/// The helper's exit, Ctrl-C included, stops the pre-create hook or git's add.
fn new_worktree(
    order: NewWorktreeOrder,
    withdrawn: impl Future<Output = ()> + 'static,
    ask: WindowAsk,
    client: Client,
    cx: &mut App,
) {
    let planned = new_worktree_project(&order.project, cx)
        .and_then(|project| Ok((first_tab(&order, &project, cx)?, project)));
    let (first_tab, project) = match planned {
        Ok(planned) => planned,
        Err(refusal) => {
            return client.answer_window_request(ask, ControlReply::refused(refusal));
        }
    };
    let creating = worktrees::create_worktree(
        NewWorktree {
            project,
            branch: order.branch,
            creates_branch: order.creates_branch,
            start_point: order.start_point,
            selects: order.selects_worktree,
            first_tab,
        },
        |_, _| {},
        withdrawn,
        cx,
    );
    cx.spawn(async move |cx| {
        let created = creating.await;
        let reply = cx.update(|cx| creation_reply(created, cx));
        client.answer_window_request(ask, reply);
    })
    .detach();
}

/// Refused over an alert though the worktree is made, as Swift answered it.
fn creation_reply(created: Result<CreatedWorktree, CreationFailure>, cx: &App) -> ControlReply {
    let id = match created {
        Ok(CreatedWorktree { id, alert: None }) => id,
        Ok(CreatedWorktree {
            alert: Some(words), ..
        }) => return ControlReply::refused(alert_answer(words)),
        Err(failure) => return ControlReply::refused(creation_refusal(failure)),
    };
    let branch = saved_workspace(cx)
        .and_then(|workspace| workspace.worktree(&id))
        .and_then(|worktree| worktree.branch.clone());
    json_reply(&json!({
        "branch": branch,
        "id": control_id::worktree(&id.display().to_string()),
    }))
}

fn creation_refusal(failure: CreationFailure) -> ControlRefusal {
    match failure {
        CreationFailure::InvalidBranchName(name) => ControlRefusal::InvalidBranchName { name },
        CreationFailure::Refused { title, message } => ControlRefusal::Alert { title, message },
        CreationFailure::NoProject | CreationFailure::Busy | CreationFailure::Stopped => {
            ControlRefusal::WorktreeNotCreated {}
        }
    }
}

/// Replied once it is gone and its hooks have run, or refused as Swift's was.
fn remove_worktree(order: WorktreeRemovalOrder, ask: WindowAsk, client: Client, cx: &mut App) {
    let id = order.worktree_id.clone();
    let found = saved_workspace(cx).and_then(|workspace| {
        let worktree = worktrees::worktree_with_control_id(workspace, &id)?;
        Some((worktree.id().clone(), worktrees::is_on_trunk(worktree, cx)))
    });
    let Some((worktree, keeps_branch)) = found else {
        return client.answer_window_request(
            ask,
            ControlReply::refused(ControlRefusal::NoWorktree { id }),
        );
    };
    let sessions: Vec<_> = saved_workspace(cx)
        .map(|workspace| workspace.sessions_in(&worktree).map(|it| it.id).collect())
        .unwrap_or_default();
    if !order.force && agent_launch::is_agent_working_in(&sessions, cx) {
        return client
            .answer_window_request(ask, ControlReply::refused(ControlRefusal::AgentWorking {}));
    }
    let deletes_branch = match (
        order.deletes_branch && !keeps_branch,
        order.forces_branch_deletion,
    ) {
        (false, _) => None,
        (true, false) => Some(BranchDeletion::Merged),
        (true, true) => Some(BranchDeletion::Forced),
    };
    let removing = worktrees::remove_worktree(
        RemovalOrder {
            worktree,
            deletes_branch,
            force: order.force,
        },
        cx,
    );
    cx.spawn(async move |_| {
        let reply = match removing.await {
            Ok(notices) => match notices.into_iter().next() {
                None => ControlReply::done(),
                Some(notice) => ControlReply::refused(ControlRefusal::Alert {
                    title: notice.title,
                    message: notice.message,
                }),
            },
            Err(failure) => ControlReply::refused(removal_refusal(failure, id)),
        };
        client.answer_window_request(ask, reply);
    })
    .detach();
}

fn removal_refusal(failure: RemovalFailure, id: String) -> ControlRefusal {
    match failure {
        RemovalFailure::NoWorktree => ControlRefusal::NoWorktree { id },
        RemovalFailure::NotRemovable => ControlRefusal::WorktreeNotRemovable { id },
        RemovalFailure::NotReady => ControlRefusal::WorktreeNotReady { id },
        RemovalFailure::UpdateUnderWay => ControlRefusal::UpdateUnderWay { id },
        RemovalFailure::CommitsOnNoBranch(count) => ControlRefusal::CommitsOnNoBranch {
            id,
            count: count.and_then(|count| i64::try_from(count).ok()),
        },
        RemovalFailure::Vetoed(message) => ControlRefusal::RemovalVetoed { id, message },
        RemovalFailure::NotRemoved => ControlRefusal::WorktreeNotRemoved { id },
        RemovalFailure::Refused { title, message } => ControlRefusal::Alert { title, message },
    }
}

/// Replied once git is done. Ctrl-C on the helper stops it before git writes.
fn update_worktree(
    order: WorktreeUpdateOrder,
    is_withdrawn: impl Fn() -> bool + 'static,
    ask: WindowAsk,
    client: Client,
    cx: &mut App,
) {
    cx.spawn(async move |cx| {
        let reply = match worktrees::update_on_request(&order, &is_withdrawn, cx).await {
            Ok(ended) => json_reply(&update_receipt(&ended)),
            Err(refusal) => ControlReply::refused(refusal),
        };
        client.answer_window_request(ask, reply);
    })
    .detach();
}

/// `pane` only where one was opened on the conflicts.
fn update_receipt(ended: &EndedUpdate) -> Value {
    let (word, conflicts) = match &ended.outcome {
        BaseUpdateOutcome::Updated => ("updated", &[][..]),
        BaseUpdateOutcome::Stopped { conflicted_paths } => {
            ("conflicts", conflicted_paths.as_slice())
        }
    };
    let mut receipt = json!({"conflicts": conflicts, "outcome": word});
    if let Some(pane) = ended.opened_pane() {
        receipt["pane"] = wire_uuid::text(pane.uuid()).into();
    }
    receipt
}

/// Git is read first, past the pace and in the background too, unless the
/// worktree is mid-stage.
fn describe_worktree(id: String, ask: WindowAsk, client: Client, cx: &mut App) {
    let known = known_worktree(&id, cx);
    let is_busy = known
        .as_ref()
        .is_ok_and(|folder| worktrees::stage_of(folder, cx).is_some());
    cx.spawn(async move |cx| {
        let reply = match known {
            Err(refusal) => ControlReply::refused(refusal),
            Ok(folder) => {
                let worktree_host = cx.update(|cx| {
                    let project = saved_workspace(cx)?.worktree(&folder)?.project_id.clone();
                    Hosts::of_project(&project, cx)
                });
                let is_status_fresh = match worktree_host {
                    Some(host) if !is_busy => git_state::read_status_now(folder, host, cx).await,
                    _ => false,
                };
                cx.update(|cx| description(&id, is_status_fresh, cx))
            }
        };
        client.answer_window_request(ask, reply);
    })
    .detach();
}

fn description(id: &str, is_status_fresh: bool, cx: &App) -> ControlReply {
    let Some(workspace) = saved_workspace(cx) else {
        return ControlReply::refused(ControlRefusal::NoWorktree { id: id.to_owned() });
    };
    let Some(worktree) = worktrees::worktree_with_control_id(workspace, id) else {
        return ControlReply::refused(ControlRefusal::NoWorktree { id: id.to_owned() });
    };
    let folder = worktree.id();
    let stage = worktrees::stage_of(folder, cx);
    let tabs = worktree_tabs(cx).get(folder).copied().unwrap_or_default();
    let entry = worktrees::worktree_entry(workspace, worktree, tabs, stage.is_some());
    let merge = git_state::merge_state_of(worktree, cx);
    let git = worktrees::GitDescription {
        status: git_state::status_of(folder, cx),
        is_status_fresh,
        merge: merge.as_deref(),
        last_commit: git_state::last_commit_of(worktree, cx),
        stop: worktrees::update_stop(folder, cx),
        base_update_step: worktrees::base_update_step(folder, cx),
        services: services::of_worktree(worktree, cx),
    };
    json_reply(&worktrees::worktree_description(
        entry,
        workspace.port_of(folder),
        stage,
        &git,
    ))
}

fn known_worktree(id: &str, cx: &App) -> Result<PathBuf, ControlRefusal> {
    saved_workspace(cx)
        .and_then(|workspace| worktrees::worktree_with_control_id(workspace, id))
        .map(|worktree| worktree.id().clone())
        .ok_or_else(|| ControlRefusal::NoWorktree { id: id.to_owned() })
}

fn named_or_in_view(id: Option<&str>, cx: &App) -> Result<WorktreeId, ControlRefusal> {
    match id {
        Some(id) => known_worktree(id, cx),
        None => worktree_in_view(cx)
            .cloned()
            .ok_or(ControlRefusal::NothingInView {}),
    }
}

fn rename_worktree(id: &str, name: Option<&str>, cx: &mut App) -> ControlReply {
    match known_worktree(id, cx) {
        Ok(worktree) => {
            change(cx, |store| store.set_custom_name(&worktree, name));
            ControlReply::done()
        }
        Err(refusal) => ControlReply::refused(refusal),
    }
}

/// Answered once it starts; the name lands when the agent answers.
fn auto_rename_worktree(id: &str, cx: &mut App) -> ControlReply {
    let worktree = match known_worktree(id, cx) {
        Ok(worktree) => worktree,
        Err(refusal) => return ControlReply::refused(refusal),
    };
    if worktrees::auto_rename(&worktree, cx) {
        ControlReply::done()
    } else {
        ControlReply::refused(ControlRefusal::AutoRenameUnavailable { id: id.to_owned() })
    }
}

fn select_worktree(id: &str, cx: &mut App) -> ControlReply {
    let worktree = match ready_worktree(id, cx) {
        Ok(worktree) => worktree,
        Err(refusal) => return ControlReply::refused(refusal),
    };
    let select = |cx: &mut App| {
        worktrees::show_creation(None, cx);
        change(cx, |store| store.select_worktree(Some(&worktree)));
        turned_to_selected_worktree(cx);
        ControlReply::done()
    };
    reply_unless_alerted(select, cx)
}

fn set_worktree_hidden(id: &str, is_hidden: bool, cx: &mut App) -> ControlReply {
    let worktree = match known_worktree(id, cx) {
        Ok(worktree) => worktree,
        Err(refusal) => return ControlReply::refused(refusal),
    };
    let is_hideable = saved_workspace(cx)
        .and_then(|workspace| workspace.worktree(&worktree))
        .is_some_and(|worktree| worktree.is_hideable());
    if !is_hideable {
        return ControlReply::refused(ControlRefusal::WorktreeNotHideable { id: id.to_owned() });
    }
    let is_done_by_window = main_window(cx).is_some_and(|window| {
        window
            .update(cx, |workspace, _, cx| {
                workspace.set_worktree_hidden(&worktree, is_hidden, cx)
            })
            .is_ok()
    });
    if !is_done_by_window {
        change(cx, |store| store.set_hidden(&worktree, is_hidden));
    }
    ControlReply::done()
}

fn read_global_settings(key: Option<&str>, cx: &App) -> ControlReply {
    match settings::read_global_settings(key, cx) {
        Ok(value) => json_reply(&value),
        Err(refusal) => ControlReply::refused(refusal),
    }
}

fn write_global_setting(key: &str, value: &str, cx: &mut App) -> ControlReply {
    match settings::write_global_setting(key, value, cx) {
        Ok(()) => ControlReply::done(),
        Err(refusal) => ControlReply::refused(refusal),
    }
}

/// The board and its terminals live in the workspace window; Settings is a window of its own.
fn show_view(
    view: ControlView,
    project: Option<&str>,
    is_shown: bool,
    cx: &mut App,
) -> ControlReply {
    match view {
        ControlView::AgentBoard => board_requests::show_board(is_shown, cx),
        ControlView::AllTerminals => board_requests::show_all_terminals(is_shown, cx),
        ControlView::Settings => settings::show_settings(is_shown, cx),
        ControlView::ProjectSettings => settings::show_project_settings(is_shown, project, cx),
    }
}

pub(crate) fn apply_theme(theme: &'static crate::theme::Theme, cx: &mut App) {
    change(cx, |store| store.set_theme_id(theme.id()));
    draw_in_theme(theme, cx);
}

/// The chrome and every pane.
pub(crate) fn draw_in_theme(theme: &'static crate::theme::Theme, cx: &mut App) {
    cx.global_mut::<Appearance>().theme = theme;
    if let Some(handle) = main_window(cx) {
        let _closed = handle.update(cx, |workspace, _, cx| {
            let panes = workspace.panes().clone();
            panes.update(cx, |panes, cx| panes.set_theme(theme, cx));
        });
    }
    cx.refresh_windows();
}

#[cfg(test)]
mod tests {
    use gpui::{point, px, size};
    use multishell_core::shared::id::SessionId;

    use super::*;
    use crate::detail_cover::{DetailCover, shown_cover};
    use crate::worktrees::ConflictTab;

    #[test]
    fn info_and_the_menus_tick_both_say_whether_the_debug_tools_are_on() {
        let (_folder, store) = crate::workspace::tests::store_with_one_project();
        let (cx, window) = crate::workspace::tests::window_over(store);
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

    #[test]
    fn a_selected_worktree_whose_first_tab_lacks_its_agent_is_refused_with_the_alerts_words_once() {
        let (_folder, mut store) = crate::workspace::tests::store_with_one_project();
        store.set_opens_terminal_on_select(true);
        store.set_auto_starts_agent(true);
        store.set_preferred_agent(Some("claude"));
        let (cx, _window) = crate::workspace::tests::window_over(store);
        cx.run_until_parked();
        cx.update(agent_launch::hear_that_no_agent_is_installed);
        let id = control_id::worktree("/repos/demo");

        let first = cx.update(|cx| select_worktree(&id, cx));
        cx.run_until_parked();
        let second = cx.update(|cx| select_worktree(&id, cx));
        cx.run_until_parked();

        assert!(
            matches!(&first.refusal, Some(ControlRefusal::Alert { title, .. })
                if title == "Claude Code is not installed"),
            "{first:?}"
        );
        assert_eq!(second, ControlReply::done());
        assert!(!cx.has_pending_prompt());
        let opened = cx.update(|cx| saved_workspace(cx).unwrap().sessions.len());
        assert_eq!(opened, 1);
    }

    #[test]
    fn a_request_first_opening_a_worktree_whose_saved_agent_is_missing_is_refused_with_the_alert() {
        use multishell_core::model::settings::ProjectAction;
        use multishell_core::shared::layout::SplitAxis;
        use multishell_daemon::control::SplitPaneOrder;

        struct SavedTabs {
            here: Uuid,
            there: Uuid,
            pane_there: Uuid,
        }
        type Ask = fn(&SavedTabs, &mut App) -> Option<ControlRefusal>;
        const FEATURE: &str = "/repos/feature";
        let asks: [(&str, Ask); 6] = [
            ("tabs select", |tabs, cx| select_tab(tabs.there, cx).refusal),
            ("panes select", |tabs, cx| {
                pane_requests::select_pane(tabs.pane_there, cx).refusal
            }),
            ("tabs open", |_, cx| {
                let order = NewTabOrder {
                    worktree_id: control_id::worktree(FEATURE),
                    agent_id: None,
                    task: None,
                    command: None,
                };
                new_tab(&order, cx).err()?.refusal
            }),
            ("panes split", |tabs, cx| {
                let order = SplitPaneOrder {
                    axis: SplitAxis::Horizontal,
                    tab_id: Some(tabs.there),
                    pane_id: None,
                    agent_id: None,
                    task: None,
                    command: None,
                };
                pane_requests::split_pane(&order, cx).err()?.refusal
            }),
            ("tabs move", |tabs, cx| {
                pane_requests::move_tab_to_worktree(tabs.here, &control_id::worktree(FEATURE), cx)
                    .refusal
            }),
            ("actions run", |_, cx| {
                let consent = RunConsent {
                    restart: false,
                    over_working_agent: false,
                };
                action_requests::run_action(&control_id::worktree(FEATURE), "Serve", consent, cx)
                    .refusal
            }),
        ];

        let mut answered_otherwise = Vec::new();
        for (command, ask) in asks {
            let (_folder, mut store) = crate::workspace::tests::store_with_one_project();
            let repository = Path::new("/repos/demo");
            let project = store.workspace().project(repository).unwrap();
            let mut settings = project.settings.clone();
            settings.actions = vec![ProjectAction::new("Serve", "npm run dev")];
            store.set_project_settings(repository, settings);
            let here = store.open_tab(repository, None, None).unwrap().id.uuid();
            let there = store
                .open_tab(Path::new(FEATURE), None, None)
                .unwrap()
                .clone();
            store.set_session_agent(there.focused_session_id, "claude", "Claude Code");
            store.select_worktree(Some(repository));
            let tabs = SavedTabs {
                here,
                there: there.id.uuid(),
                pane_there: there.focused_session_id.uuid(),
            };
            let (cx, window) = crate::workspace::tests::window_over(store);
            cx.run_until_parked();

            let refusal = cx.update(|cx| {
                cx.set_global(MainWindow(window));
                agent_launch::hear_that_no_agent_is_installed(cx);
                ask(&tabs, cx)
            });
            cx.run_until_parked();

            let is_the_alert = matches!(&refusal, Some(ControlRefusal::Alert { title, .. })
                if title == "Claude Code is not installed");
            if !is_the_alert || cx.has_pending_prompt() {
                answered_otherwise.push((command, refusal, cx.has_pending_prompt()));
            }
        }
        assert!(answered_otherwise.is_empty(), "{answered_otherwise:?}");
    }

    #[test]
    fn a_create_is_answered_with_what_it_alerted_though_the_worktree_is_made() {
        let (_folder, store) = crate::workspace::tests::store_with_one_project();
        let (cx, _window) = crate::workspace::tests::window_over(store);
        let words = crate::alert_words::no_port_block("feature");
        let created = |alert| {
            let id = PathBuf::from("/repos/feature");
            cx.update(|cx| creation_reply(Ok(CreatedWorktree { id, alert }), cx))
        };

        assert_eq!(created(None).refusal, None);
        assert_eq!(
            created(Some(words.clone())).refusal,
            Some(alert_answer(words))
        );
    }

    #[test]
    fn debug_info_is_shown_over_the_panes_only_while_the_tools_are_on() {
        let (_folder, store) = crate::workspace::tests::store_with_one_project();
        let (cx, window) = crate::workspace::tests::window_over(store);

        cx.update(|cx| {
            let refusal = |reply: ControlReply| reply.refusal;
            assert_eq!(
                refusal(debug_requests::show_info(true, cx)),
                Some(ControlRefusal::DebugToolsOff {})
            );
            set_debug_tools_on(true, cx);
            assert_eq!(
                refusal(debug_requests::show_info(true, cx)),
                refusal(no_window())
            );
            cx.set_global(MainWindow(window));
            for (is_shown, cover) in [(true, Some(DetailCover::DebugInfo)), (false, None)] {
                assert_eq!(refusal(debug_requests::show_info(is_shown, cx)), None);
                assert_eq!(shown_cover(cx), cover);
            }
            crate::agents::set_board_shown(true, cx);
            assert_eq!(refusal(debug_requests::show_info(false, cx)), None);
            assert!(crate::agents::is_board_shown(cx));
        });
    }

    #[test]
    fn a_missing_folders_alert_is_the_helpers_answer_and_none_goes_up_in_the_window() {
        use multishell_core::shared::layout::SplitAxis;
        use multishell_daemon::control::SplitPaneOrder;

        let (_folder, mut store) = crate::workspace::tests::store_with_one_project();
        let (repository, feature) = (Path::new("/repos/demo"), Path::new("/repos/feature"));
        let here = store.open_tab(repository, None, None).unwrap().id.uuid();
        let there = store.open_tab(feature, None, None).unwrap().clone();
        let (there, pane) = (there.id.uuid(), there.focused_session_id.uuid());
        store.select_worktree(Some(repository));
        let (cx, window) = crate::workspace::tests::window_over(store);
        let id = control_id::worktree("/repos/feature");
        let new_tab_there = NewTabOrder {
            worktree_id: id.clone(),
            agent_id: None,
            task: None,
            command: None,
        };
        let split_there = SplitPaneOrder {
            axis: SplitAxis::Horizontal,
            tab_id: Some(there),
            pane_id: None,
            agent_id: None,
            task: None,
            command: None,
        };

        let replies = cx.update(|cx| {
            cx.set_global(MainWindow(window));
            worktrees::lose_folder_for_test("/repos/feature", cx);
            [
                ("worktrees select", select_worktree(&id, cx)),
                ("tabs open", new_tab(&new_tab_there, cx).unwrap_err()),
                ("tabs select", select_tab(there, cx)),
                (
                    "tabs move",
                    pane_requests::move_tab_to_worktree(here, &id, cx),
                ),
                ("panes select", pane_requests::select_pane(pane, cx)),
                (
                    "panes split",
                    pane_requests::split_pane(&split_there, cx).unwrap_err(),
                ),
            ]
        });
        cx.run_until_parked();

        for (command, reply) in replies {
            let Some(ControlRefusal::Alert { title, message }) = reply.refusal else {
                panic!("{command}: {reply:?}");
            };
            assert_eq!(title, "Worktree directory is missing", "{command}");
            assert!(message.contains("/repos/feature"), "{command}: {message}");
        }
        assert!(!cx.has_pending_prompt());
        cx.update(|cx| {
            let workspace = saved_workspace(cx).unwrap();
            assert_eq!(workspace.sessions.len(), 2);
            assert_eq!(workspace.selected_worktree_id.as_deref(), Some(repository));
        });
    }

    #[test]
    fn show_prints_the_worktrees_stop_and_once_an_update_is_under_way_its_step() {
        use multishell_daemon::WorktreeStatus;
        use multishell_daemon::worktrees::UpdateMethod;

        let (_folder, store) = crate::workspace::tests::store_with_one_project();
        let (cx, _window) = crate::workspace::tests::window_over(store);
        let feature = Path::new("/repos/feature");
        let id = control_id::worktree("/repos/feature");
        let stopped = WorktreeStatus {
            unfinished_update: Some(UpdateMethod::Merge),
            conflicted: 1,
            ..WorktreeStatus::default()
        };

        cx.update(|cx| {
            crate::git_state::hear_status_for_test(feature.to_owned(), stopped, cx);
            let shown = |cx: &App| -> Value {
                serde_json::from_str(&description(&id, true, cx).output.unwrap()).unwrap()
            };
            assert_eq!(
                shown(cx)["status"]["unfinishedUpdate"],
                json!({"conflicts": 1, "method": "merge"})
            );

            let step = worktrees::BaseUpdateStep::Fetching;
            worktrees::set_base_update_step_for_test(feature, Some(step), cx);
            assert_eq!(shown(cx)["baseUpdateStep"], "fetching");
        });
    }

    #[test]
    fn an_updates_receipt_says_how_it_ended_its_conflicts_and_the_pane_opened_on_them() {
        let stopped = |conflict_tab| EndedUpdate {
            outcome: BaseUpdateOutcome::Stopped {
                conflicted_paths: vec!["a.txt".to_owned()],
            },
            conflict_tab,
        };
        let updated = EndedUpdate {
            outcome: BaseUpdateOutcome::Updated,
            conflict_tab: ConflictTab::NotWanted,
        };
        let pane = SessionId::new();

        assert_eq!(
            update_receipt(&stopped(ConflictTab::NotWanted)),
            json!({"conflicts": ["a.txt"], "outcome": "conflicts"})
        );
        assert_eq!(
            update_receipt(&stopped(ConflictTab::Opened(pane))),
            json!({
                "conflicts": ["a.txt"],
                "outcome": "conflicts",
                "pane": wire_uuid::text(pane.uuid()),
            })
        );
        assert_eq!(
            update_receipt(&updated),
            json!({"conflicts": [], "outcome": "updated"})
        );
    }

    #[test]
    fn the_helper_is_refused_a_project_not_in_the_sidebar_and_given_one_that_is() {
        let (_folder, store) = crate::workspace::tests::store_with_one_project();
        let (cx, _window) = crate::workspace::tests::window_over(store);

        cx.update(|cx| {
            let listed = saved_workspace(cx).unwrap().projects[0].id().clone();
            let id = control_id::project(&listed.display().to_string());
            assert_eq!(project_requests::named_project(&id, cx), Ok(listed));
            assert_eq!(
                project_requests::named_project("p-00000000", cx),
                Err(ControlRefusal::NoProject {
                    id: "p-00000000".to_owned()
                })
            );
        });
    }

    #[test]
    fn a_folder_inside_a_linked_worktree_names_that_worktrees_project() {
        let mut workspace = SavedWorkspace::default();
        workspace
            .projects
            .push(multishell_core::model::project::Project::new(Path::new(
                "/code/widgets",
            )));
        workspace
            .worktrees
            .push(multishell_core::model::worktree::Worktree::new(
                Path::new("/code/widgets-worktrees/feat"),
                PathBuf::from("/code/widgets"),
                "a".to_owned(),
            ));

        assert_eq!(
            project_holding(&workspace, Path::new("/code/widgets-worktrees/feat/src")),
            Some(PathBuf::from("/code/widgets"))
        );
        assert_eq!(
            project_holding(&workspace, Path::new("/code/widgets/src")),
            Some(PathBuf::from("/code/widgets"))
        );
        assert_eq!(project_holding(&workspace, Path::new("/elsewhere")), None);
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
    fn info_lists_the_settings_window_beside_the_main_one_and_says_which_is_minimized() {
        let (_folder, store) = crate::workspace::tests::store_with_one_project();
        let (cx, window) = crate::workspace::tests::window_over(store);
        cx.update(|cx| {
            cx.set_global(MainWindow(window));
            settings::show(None, cx);
            crate::platform::minimize_for_test(window.into(), cx);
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
        assert_eq!(
            windows,
            [("main", true), ("com_apple_SwiftUI_Settings_window", false)]
        );
    }

    #[test]
    fn info_prints_the_swift_apps_fields_and_one_main_window() {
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
