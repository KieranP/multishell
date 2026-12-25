//! A project row's context menu, and the question its Remove Project asks. See
//! docs/design/worktrees/sidebar.md.

use gpui::{Context, Window};
use multishell_core::model::project::{Project, ProjectId};
use multishell_ui::components::context_menu::ContextMenuItem;

use super::{Sidebar, SidebarEvent, menu_action};
use crate::file_actions::reveal_in_file_browser_label;
use crate::projects;
use crate::questions::{Confirmation, confirm};
use crate::words::t;
use crate::workspace_state::saved_workspace;
use crate::worktrees;

impl Sidebar {
    /// Asks first, naming what goes, the shells it closes, and what stays on disk.
    fn confirm_removal(
        &mut self,
        project: &Project,
        window: &mut Window,
        cx: &mut Context<Sidebar>,
    ) {
        let id = project.id().clone();
        let panes = self.panes.read(cx);
        let live_terminals = projects::live_terminals_closed_by_removing(&id, panes, cx);
        let answer = confirm(
            Confirmation::RemoveProject(id.clone()),
            &t!("project-removal-title", name = project.name()),
            &projects::removal_message(live_terminals),
            &t!("project-removal-remove"),
            window,
            cx,
        );
        cx.spawn(async move |_, cx| {
            if answer.await {
                cx.update(|cx| projects::remove_project(&id, cx));
            }
        })
        .detach();
    }

    pub(super) fn project_menu_items(
        &self,
        id: &ProjectId,
        cx: &Context<Sidebar>,
    ) -> Option<Vec<ContextMenuItem>> {
        let project = saved_workspace(cx)?.project(id)?.clone();
        let is_here = project.host.is_none();
        let sidebar = cx.entity();
        let item = |label, act| menu_action(&sidebar, label, act);
        let new_worktree_for = id.clone();
        let new_worktree = item(
            t!("menu-new-worktree"),
            Box::new(move |_, _, cx| {
                cx.emit(SidebarEvent::NewWorktree(new_worktree_for.clone()));
            }),
        );
        let fetched = id.clone();
        let fetch = item(
            t!("action-fetch"),
            Box::new(move |_, _, cx| projects::fetch_from_menu(fetched.clone(), cx)),
        )
        .disabled(projects::is_fetching(id, cx));
        let refreshed = id.clone();
        let refresh = item(
            t!("action-refresh"),
            Box::new(move |_, _, cx| {
                worktrees::refresh_project_on_request(refreshed.clone(), cx).detach();
            }),
        );
        let revealed = id.clone();
        let reveal = item(
            reveal_in_file_browser_label(),
            Box::new(move |_, _, cx| multishell_platform::reveal_in_file_browser(&revealed, cx)),
        );
        let settings_of = id.clone();
        let project_settings = item(
            t!("action-project-settings"),
            Box::new(move |_, _, cx| crate::settings::show_project(&settings_of, cx)),
        );
        let remove = item(
            t!("action-remove-project"),
            Box::new(move |sidebar, window, cx| sidebar.confirm_removal(&project, window, cx)),
        );
        let mut items = vec![
            new_worktree,
            refresh,
            fetch,
            ContextMenuItem::Separator,
            project_settings,
        ];
        items.extend(is_here.then_some(reveal));
        items.extend([ContextMenuItem::Separator, remove]);
        Some(items)
    }
}

#[cfg(test)]
mod tests {
    use multishell_core::model::worktree::WorktreeId;
    use std::path::PathBuf;

    use gpui::{TestAppContext, VisualTestContext};

    use super::*;
    use crate::workspace::tests::{store_with_a_project_on, window_over};

    const PROJECT: &str = "/repos/demo";
    const FEATURE: &str = "/repos/feature";

    fn project_menu(
        host: Option<&str>,
    ) -> (
        tempfile::TempDir,
        TestAppContext,
        VisualTestContext,
        Vec<ContextMenuItem>,
    ) {
        let (folder, store) = store_with_a_project_on(host);
        let (cx, window) = window_over(store);
        let mut visual = VisualTestContext::from_window(window.into(), &cx);
        let items = window
            .update(&mut visual, |workspace, _, cx| {
                workspace.sidebar().update(cx, |sidebar, cx| {
                    sidebar.project_menu_items(&ProjectId::new(PROJECT), cx)
                })
            })
            .unwrap()
            .unwrap();
        (folder, cx, visual, items)
    }

    fn labels(items: &[ContextMenuItem]) -> Vec<Option<&str>> {
        items.iter().map(ContextMenuItem::label_for_test).collect()
    }

    #[test]
    fn a_projects_menu_refreshes_and_reveals_it_where_this_machine_has_its_folder() {
        let reveal = reveal_in_file_browser_label();
        let (_folder, _cx, mut visual, items) = project_menu(None);
        assert_eq!(
            labels(&items),
            [
                Some("New Worktree…"),
                Some("Refresh"),
                Some("Fetch"),
                None,
                Some("Project Settings…"),
                Some(reveal.as_str()),
                None,
                Some("Remove Project…"),
            ]
        );
        visual.update(|window, cx| items[5].click_for_test(window, cx));
        let revealed = visual.update(|_, cx| multishell_platform::revealed_paths_for_test(cx));
        assert_eq!(revealed, [PathBuf::from(PROJECT)]);

        let (_folder, _cx, _visual, remote) = project_menu(Some("build-box"));
        assert!(labels(&remote).contains(&Some("Refresh")));
        assert!(!labels(&remote).contains(&Some(reveal.as_str())));
    }

    #[test]
    fn a_projects_removal_warns_of_the_terminals_running_and_of_a_hosts_that_may_be() {
        let warning = |host, starts_a_shell: bool| {
            let (_folder, mut store) = store_with_a_project_on(host);
            let mut open = |worktree: &str| {
                let tab = store
                    .open_tab(&WorktreeId::new(worktree), None, None)
                    .unwrap();
                tab.focused_session_id
            };
            let (shown, _) = (open(PROJECT), open(FEATURE));
            store.select_worktree(Some(&WorktreeId::new(PROJECT)));
            let (cx, window) = window_over(store);
            let mut visual = VisualTestContext::from_window(window.into(), &cx);
            visual.run_until_parked();
            let items = window
                .update(&mut visual, |workspace, _, cx| {
                    if starts_a_shell {
                        let pane = workspace.panes().read(cx).pane(shown).unwrap().clone();
                        pane.update(cx, |pane, cx| pane.hold_shell_for_test(cx));
                    }
                    workspace.sidebar().update(cx, |sidebar, cx| {
                        sidebar.project_menu_items(&ProjectId::new(PROJECT), cx)
                    })
                })
                .unwrap()
                .unwrap();
            let remove = items.last().unwrap();
            visual.update(|window, cx| remove.click_for_test(window, cx));
            let (_, message) = visual.pending_prompt().unwrap();
            message
        };

        assert_eq!(warning(None, false), projects::removal_message(0));
        assert_eq!(warning(None, true), projects::removal_message(1));
        assert_eq!(
            warning(Some("build-box"), false),
            projects::removal_message(2)
        );
    }
}
