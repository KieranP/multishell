//! The helper's requests only the window answers, as this machine's daemon forwards them. See
//! docs/develop/helper.md.

use gpui::{App, Entity};
use multishell_core::model::project::HostName;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::id::PaneId;
use multishell_daemon::control::{
    ControlRefusal, ControlReply, ControlRequest, control_id, pretty_json,
};
use multishell_daemon::{Client, WindowRequest};
use multishell_services::PullRequestPageParts;
use serde_json::Value;
use tokio::sync::mpsc::UnboundedReceiver;

use crate::alerts::outcome_or_newest_alert;
use crate::debug_tools::set_debug_tools_on;
use crate::project_actions::RunConsent;
use crate::terminal::TerminalPane;
use crate::workspace::workspace_window;

mod action_requests;
mod app_requests;
mod board_requests;
mod debug_requests;
mod file_tab_find_requests;
mod file_tab_requests;
mod files_listing;
mod files_requests;
mod global_settings_requests;
mod handoff_requests;
mod main_window_requests;
mod main_window_state;
mod menu_requests;
mod pane_description;
mod pane_find_requests;
mod pane_requests;
mod pane_terminal_requests;
mod pending_answer;
mod project_requests;
mod project_settings_requests;
mod review_requests;
mod scroll_requests;
mod service_requests;
mod settings_requests;
mod shell_start;
mod state_clearing_requests;
mod switcher_requests;
mod tab_descriptions;
mod worktree_description;
mod worktree_requests;

#[cfg(test)]
pub(crate) use global_settings_requests::write_global_setting;
use pending_answer::PendingAnswer;
use shell_start::answer_once_shell_is_up;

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
    let pending = PendingAnswer::new(asked.ask, client);
    let asked_withdrawn = asked.withdrawn();
    let is_withdrawn = asked.withdrawal_check();
    let reply = match asked.request {
        ControlRequest::Info {} => app_requests::info(cx),
        ControlRequest::BringForward {} => main_window_requests::bring_forward(cx),
        ControlRequest::Quit { force } => app_requests::quit(force, cx),
        ControlRequest::ResizeWindow { width, height } => {
            main_window_requests::resize_window(width, height, cx)
        }
        ControlRequest::SetFullScreen { on } => main_window_requests::set_full_screen(on, cx),
        ControlRequest::SetPanelWidth { panel, width } => {
            main_window_requests::set_panel_width(panel, width, cx)
        }
        ControlRequest::Screenshot { pane } => {
            return app_requests::screenshot(pane, pending, cx);
        }
        ControlRequest::NewTab { order } => {
            return answer_once_shell_is_up(pane_requests::new_tab(&order, cx), pending, cx);
        }
        ControlRequest::SelectTab { id } => pane_requests::select_tab(id, cx).into(),
        ControlRequest::ListTabs { worktree } => tab_descriptions::list_tabs(worktree.as_ref(), cx),
        ControlRequest::DescribeTab { id } => tab_descriptions::show_tab(id, cx).into(),
        ControlRequest::RenameTab { id, title } => {
            pane_requests::rename_tab(id, title.as_deref(), cx).into()
        }
        ControlRequest::DescribePane { id } => pane_description::show_pane(id, cx),
        ControlRequest::FindInPane { id, action } => {
            return pane_find_requests::find_in_pane(id, &action, pending, cx);
        }
        ControlRequest::TypeIntoPane {
            id,
            text,
            pressing_return,
        } => pane_terminal_requests::type_into_pane(id, &text, pressing_return, cx).into(),
        ControlRequest::PasteIntoPane { id, text } => {
            pane_terminal_requests::paste_into_pane(id, &text, cx).into()
        }
        ControlRequest::PressKeys { id, keys } => {
            pane_terminal_requests::press_keys(id, &keys, cx).into()
        }
        ControlRequest::ReadPane {
            id,
            including_scrollback,
        } => pane_terminal_requests::read_pane(id, including_scrollback, cx).into(),
        ControlRequest::ClearPaneState { id } => {
            return state_clearing_requests::clear_pane_state(id, pending, cx);
        }
        ControlRequest::ClearTabState { id } => {
            return state_clearing_requests::clear_tab_state(id, pending, cx);
        }
        ControlRequest::ClearWorktreeState { worktree } => {
            return state_clearing_requests::clear_worktree_state(&worktree, pending, cx);
        }
        ControlRequest::ReadGlobalSettings { key } => {
            global_settings_requests::read(key.as_deref(), cx).into()
        }
        ControlRequest::WriteGlobalSetting { key, value } => {
            global_settings_requests::write_global_setting(&key, &value, cx).into()
        }
        ControlRequest::ReadProjectSettings { project, key } => {
            project_settings_requests::read(&project, key.as_deref(), cx).into()
        }
        ControlRequest::WriteProjectSetting {
            project,
            key,
            value,
        } => project_settings_requests::write(&project, &key, &value, cx).into(),
        ControlRequest::ListProjects {} => project_requests::list_projects(cx),
        ControlRequest::AddProject { path, host } => {
            return project_requests::add_project(path, host.or(asking_host), pending, cx);
        }
        ControlRequest::RemoveProject { project, force } => {
            project_requests::remove_project(&project, force, cx).into()
        }
        ControlRequest::MoveProject {
            project,
            placement,
            anchor,
        } => project_requests::move_project(&project, placement, &anchor, cx).into(),
        ControlRequest::SetProjectExpanded { project, expanded } => {
            project_requests::set_expanded(&project, expanded, cx).into()
        }
        ControlRequest::SetHiddenSectionExpanded { project, expanded } => {
            project_requests::set_hidden_section_expanded(&project, expanded, cx).into()
        }
        ControlRequest::RefreshProject { project } => {
            return project_requests::refresh_project(project, pending, cx);
        }
        ControlRequest::ListSidebar {} => project_requests::list_sidebar(cx),
        ControlRequest::FilterSidebar { text } => {
            project_requests::filter_sidebar(&text, cx).into()
        }
        ControlRequest::FetchProject { project } => {
            return project_requests::fetch_project(&project, pending, cx);
        }
        ControlRequest::ListWorktrees { project } => {
            worktree_requests::list_worktrees(project.as_ref(), cx).into()
        }
        ControlRequest::NewWorktree { order } => {
            return worktree_requests::new_worktree(order, asked_withdrawn, pending, cx);
        }
        ControlRequest::RemoveWorktree { order } => {
            return worktree_requests::remove_worktree(order, pending, cx);
        }
        ControlRequest::UpdateWorktree { order } => {
            return worktree_requests::update_worktree(order, is_withdrawn, pending, cx);
        }
        ControlRequest::DescribeWorktree { worktree } => {
            return worktree_requests::describe_worktree(worktree, pending, cx);
        }
        ControlRequest::RenameWorktree { worktree, name } => {
            worktree_requests::rename_worktree(&worktree, name.as_deref(), cx).into()
        }
        ControlRequest::AutoRenameWorktree { worktree } => {
            worktree_requests::auto_rename_worktree(&worktree, cx).into()
        }
        ControlRequest::SelectWorktree { worktree } => {
            worktree_requests::select_worktree(&worktree, cx).into()
        }
        ControlRequest::SetWorktreeHidden { worktree, hidden } => {
            worktree_requests::set_worktree_hidden(&worktree, hidden, cx).into()
        }
        ControlRequest::ListActions { worktree } => {
            action_requests::list_actions(&worktree, cx).into()
        }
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
            action_requests::run_action(&worktree, &name, consent, cx).into()
        }
        ControlRequest::SplitPane { order } => {
            let split = pane_requests::split_pane(&order, cx);
            return answer_once_shell_is_up(split, pending, cx);
        }
        ControlRequest::SelectPane { id } => pane_requests::select_pane(id, cx).into(),
        ControlRequest::ClosePane { id, force } => pane_requests::close_pane(id, force, cx).into(),
        ControlRequest::CloseTab { id, force } => pane_requests::close_tab(id, force, cx).into(),
        ControlRequest::MoveTab {
            id,
            placement,
            anchor,
        } => pane_requests::move_tab(id, placement, anchor, cx).into(),
        ControlRequest::MoveTabToNewGroup { id } => {
            pane_requests::move_tab_to_new_group(id, cx).into()
        }
        ControlRequest::MoveTabToWorktree { id, worktree } => {
            pane_requests::move_tab_to_worktree(id, &worktree, cx).into()
        }
        ControlRequest::ResizeGroups { worktree, shares } => {
            pane_requests::resize_groups(&worktree, &shares, cx).into()
        }
        ControlRequest::ResizeSplit { tab, path, shares } => {
            pane_requests::resize_split(tab, &path, &shares, cx).into()
        }
        ControlRequest::OpenAllChangesTab { worktree } => {
            file_tab_requests::open_all_changes_tab(&worktree, cx).into()
        }
        ControlRequest::OpenFileTab { worktree, path } => {
            return file_tab_requests::open_file_tab(worktree, path, pending, cx);
        }
        ControlRequest::StepToChange { tab, direction } => {
            file_tab_requests::step_to_change(tab, direction, cx).into()
        }
        ControlRequest::FindInFileTab { id, action } => {
            file_tab_find_requests::find_in_file_tab(id, &action, cx).into()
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
        ControlRequest::ScrollView { order } => {
            return scroll_requests::scroll(&order, is_withdrawn, pending, cx);
        }
        ControlRequest::DebugNotifications {} => board_requests::debug_notifications(cx),
        ControlRequest::ReportPaneState { report } => {
            return board_requests::report_pane_state(*report, pending, cx);
        }
        ControlRequest::ShowView { view, project } => {
            app_requests::show_view(view, project.as_ref(), true, cx)
        }
        ControlRequest::HideView { view } => app_requests::show_view(view, None, false, cx),
        ControlRequest::ShowServicePage { page, worktree } => {
            service_requests::show_page(page, worktree.as_ref(), cx).into()
        }
        ControlRequest::StandInServices { json } => {
            return service_requests::stand_in(json.as_deref(), pending, cx);
        }
        ControlRequest::ShowSettingsPage {
            page,
            is_in_project,
            project,
        } => settings_requests::show_page(page, is_in_project, project.as_ref(), cx).into(),
        ControlRequest::SettingsScreenshot {} => {
            return settings_requests::screenshot(pending, cx);
        }
        ControlRequest::ListFiles {} => files_requests::list_files(cx).into(),
        ControlRequest::FilterFiles { text } => files_requests::filter_files(&text, cx).into(),
        ControlRequest::SetFilesFolderExpanded { path, expanded } => {
            files_requests::set_folder_expanded(&path, expanded, cx).into()
        }
        ControlRequest::SearchFiles { query } => {
            return files_requests::search_files(query, pending, cx);
        }
        ControlRequest::ListReviewComments { worktree } => {
            review_requests::list_comments(worktree.as_ref(), cx).into()
        }
        ControlRequest::AddReviewComment { order } => {
            return review_requests::add_comment(order, pending, cx);
        }
        ControlRequest::SendReview { worktree, to } => {
            return review_requests::send_review(worktree, to, pending, cx);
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
                pending,
                cx,
            );
        }
        ControlRequest::SendCiFailures { worktree, to } => {
            return handoff_requests::send_ci_failures(worktree, to, asked_withdrawn, pending, cx);
        }
        ControlRequest::ClearReviewComments {
            worktree,
            sent_only,
        } => review_requests::clear_comments(worktree.as_ref(), sent_only, cx).into(),
        ControlRequest::ListMenuItems {} => menu_requests::list_menu_items(cx),
        ControlRequest::PerformMenuItem { path } => {
            menu_requests::perform_menu_item(&path, cx).into()
        }
        ControlRequest::QuickSwitcher { order } => {
            return switcher_requests::quick_switcher(order, pending, cx);
        }
        ControlRequest::DismissPresentation {} => app_requests::dismiss_presentation(cx),
    };
    pending.answer(reply);
}

fn no_window() -> ControlReply {
    ControlReply::refused(ControlRefusal::NoWindow {})
}

fn open_pane(id: PaneId, cx: &App) -> Option<Entity<TerminalPane>> {
    let window = workspace_window(cx)?.read(cx).ok()?;
    window.panes().read(cx).pane(id).cloned()
}

fn json_reply(value: &Value) -> ControlReply {
    match pretty_json(value) {
        Ok(text) => ControlReply::output(text),
        Err(_) => ControlReply::refused(ControlRefusal::ReplyNotEncoded {}),
    }
}

fn not_ready(worktree: &WorktreeId) -> ControlRefusal {
    ControlRefusal::WorktreeNotReady {
        id: control_id::worktree(worktree),
    }
}

/// An alert `act` raises at once answers its request instead.
fn unless_alerted<T>(act: impl FnOnce(&mut App) -> T, cx: &mut App) -> Result<T, ControlRefusal> {
    outcome_or_newest_alert(act, cx).map_err(ControlRefusal::from)
}

#[cfg(test)]
mod tests {
    mod answers;
    mod in_view;

    use multishell_core::model::project::ProjectId;
    use std::path::{Path, PathBuf};

    use gpui::{ClipboardItem, Image, ImageFormat, WindowHandle};
    use multishell_daemon::control::NewTabOrder;
    use multishell_daemon::{SessionSummary, SessionUpdate};
    use multishell_test_support::scratch::scratch_dir;
    use uuid::Uuid;

    use super::pane_requests::{new_tab, select_tab};
    use super::worktree_requests::select_worktree;
    use super::*;
    use crate::agent_launch;
    use crate::drops_directory::DropsDirectory;
    use crate::menus::{menu_item_at, menu_items_now, perform};
    use crate::workspace::Workspace;
    use crate::workspace_state::{change, saved_workspace};
    use crate::worktrees;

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
            ("tabs select", |tabs, cx| select_tab(tabs.there, cx).err()),
            ("panes select", |tabs, cx| {
                pane_requests::select_pane(tabs.pane_there, cx).err()
            }),
            ("tabs open", |_, cx| {
                let order = NewTabOrder {
                    worktree: control_id::worktree(FEATURE),
                    agent_id: None,
                    task: None,
                    command: None,
                };
                new_tab(&order, cx).err()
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
                pane_requests::split_pane(&order, cx).err()
            }),
            ("tabs move", |tabs, cx| {
                pane_requests::move_tab_to_worktree(tabs.here, &control_id::worktree(FEATURE), cx)
                    .err()
            }),
            ("actions run", |_, cx| {
                let consent = RunConsent {
                    restart: false,
                    over_working_agent: false,
                };
                action_requests::run_action(&control_id::worktree(FEATURE), "Serve", consent, cx)
                    .err()
            }),
        ];

        let mut answered_otherwise = Vec::new();
        for (command, ask) in asks {
            let (_folder, mut store) = crate::workspace::tests::store_with_one_project();
            let repository = Path::new("/repos/demo");
            let project = store
                .workspace()
                .project(&ProjectId::new(repository))
                .unwrap();
            let mut settings = project.settings.clone();
            settings.actions = vec![ProjectAction::new("Serve", "npm run dev")];
            store.set_project_settings(&ProjectId::new(repository), settings);
            let here = store
                .open_tab(&WorktreeId::new(repository), None, None)
                .unwrap()
                .id
                .uuid();
            let there = store
                .open_tab(&WorktreeId::new(FEATURE), None, None)
                .unwrap()
                .clone();
            store.set_session_agent(there.focused_session_id, "claude", "Claude Code");
            store.select_worktree(Some(&WorktreeId::new(repository)));
            let tabs = SavedTabs {
                here,
                there: there.id.uuid(),
                pane_there: there.focused_session_id.uuid(),
            };
            let (cx, _window) = crate::workspace::tests::window_over(store);
            cx.run_until_parked();

            let refusal = cx.update(|cx| {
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
    fn a_missing_folders_alert_is_the_helpers_answer_and_none_goes_up_in_the_window() {
        use multishell_core::shared::layout::SplitAxis;
        use multishell_daemon::control::SplitPaneOrder;

        let (_folder, mut store) = crate::workspace::tests::store_with_one_project();
        let (repository, feature) = (Path::new("/repos/demo"), Path::new("/repos/feature"));
        let here = store
            .open_tab(&WorktreeId::new(repository), None, None)
            .unwrap()
            .id
            .uuid();
        let there = store
            .open_tab(&WorktreeId::new(feature), None, None)
            .unwrap()
            .clone();
        let (there, pane) = (there.id.uuid(), there.focused_session_id.uuid());
        store.select_worktree(Some(&WorktreeId::new(repository)));
        let (cx, _window) = crate::workspace::tests::window_over(store);
        let id = control_id::worktree("/repos/feature");
        let new_tab_there = NewTabOrder {
            worktree: id.clone(),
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

        let refusals = cx.update(|cx| {
            worktrees::lose_folder_for_test("/repos/feature", cx);
            [
                ("worktrees select", select_worktree(&id, cx).unwrap_err()),
                ("tabs open", new_tab(&new_tab_there, cx).unwrap_err()),
                ("tabs select", select_tab(there, cx).unwrap_err()),
                (
                    "tabs move",
                    pane_requests::move_tab_to_worktree(here, &id, cx).unwrap_err(),
                ),
                (
                    "panes select",
                    pane_requests::select_pane(pane, cx).unwrap_err(),
                ),
                (
                    "panes split",
                    pane_requests::split_pane(&split_there, cx).unwrap_err(),
                ),
            ]
        });
        cx.run_until_parked();

        for (command, refusal) in refusals {
            let ControlRefusal::Alert { title, message } = refusal else {
                panic!("{command}: {refusal:?}");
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

    pub(super) const REPOSITORY: &str = "/repos/demo";
    pub(super) const FEATURE: &str = "/repos/feature";

    /// A pane in each of two worktrees, the first's in view.
    pub(super) struct TwoPanes {
        _folder: tempfile::TempDir,
        pub(super) cx: gpui::TestAppContext,
        pub(super) window: WindowHandle<Workspace>,
        pub(super) in_view: PaneId,
        pub(super) out_of_view: PaneId,
    }

    pub(super) fn a_pane_in_each_worktree() -> TwoPanes {
        a_pane_in_each_worktree_on(None)
    }

    pub(super) fn a_pane_in_each_worktree_on(host: Option<&str>) -> TwoPanes {
        let (folder, mut store) = crate::workspace::tests::store_with_a_project_on(host);
        let mut open = |worktree: &str| {
            let tab = store
                .open_tab(&WorktreeId::new(worktree), None, None)
                .unwrap();
            tab.focused_session_id
        };
        let (in_view, out_of_view) = (open(REPOSITORY), open(FEATURE));
        store.select_worktree(Some(&WorktreeId::new(FEATURE)));
        let (cx, window) = crate::workspace::tests::window_over(store);
        cx.run_until_parked();
        cx.update(|cx| {
            change(cx, |store| {
                store.select_worktree(Some(&WorktreeId::new(REPOSITORY)))
            })
        });
        cx.run_until_parked();
        TwoPanes {
            _folder: folder,
            cx,
            window,
            in_view,
            out_of_view,
        }
    }

    impl TwoPanes {
        /// Gives the folder a paste of it is saved in, there only once one is.
        pub(in crate::window_requests) fn copy_an_image(&mut self) -> (tempfile::TempDir, PathBuf) {
            let scratch = scratch_dir("drops");
            let drops = scratch.path().join("drops");
            self.cx
                .update(|cx| cx.set_global(DropsDirectory(drops.clone())));
            let image = Image::from_bytes(ImageFormat::Png, b"shot".to_vec());
            self.cx.write_to_clipboard(ClipboardItem {
                entries: vec![image.into()],
            });
            (scratch, drops)
        }

        pub(in crate::window_requests) fn choose_paste_from_the_menu_bar(&mut self) {
            self.cx.update(|cx| {
                let path = ["Edit", "Paste"].map(str::to_owned);
                let items = menu_items_now(cx);
                let command = menu_item_at(&path, &items).unwrap().command.clone();
                perform(command, cx);
            });
            self.cx.run_until_parked();
        }

        pub(in crate::window_requests) fn start_a_shell_in(
            &mut self,
            session: PaneId,
            summary: &SessionSummary,
        ) {
            self.window
                .update(&mut self.cx, |workspace, _, cx| {
                    let pane = workspace.panes().read(cx).pane(session).unwrap().clone();
                    pane.update(cx, |pane, cx| {
                        pane.hold_shell_for_test(cx);
                        let summary = SessionUpdate::Changed(summary.clone());
                        pane.apply_for_test(vec![summary], cx);
                    });
                })
                .unwrap();
            self.cx.run_until_parked();
        }
    }
}
