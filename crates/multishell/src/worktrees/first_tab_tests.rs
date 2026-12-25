//! Whether a create over real git opens a first tab in the window that selects it.

use multishell_core::model::worktree::WorktreeId;
use multishell_test_support::scratch::shell_wait_for;

use super::NewWorktree;
use super::stages::{self, stage_of};
use crate::agent_launch::{FirstTab, pending_task_for_test};
use crate::scratch_project::scratch;
use crate::workspace::tests::show_window_in;
use crate::workspace_state::{change, saved_workspace};

#[test]
fn a_create_opens_no_first_tab_where_only_selecting_a_worktree_opens_one() {
    for post_create_hook in ["", "true"] {
        let mut scratch = scratch();
        scratch.set_own_hook(post_create_hook);
        scratch.cx.update(|cx| {
            change(cx, |store| {
                store.set_opens_terminal_on_create(false);
                store.set_opens_terminal_on_select(true);
            });
        });
        show_window_in(&mut scratch.cx);

        let made = scratch.create("feat");
        scratch.cx.run_until_parked();

        scratch.cx.update(|cx| {
            let workspace = saved_workspace(cx).unwrap();
            assert_eq!(
                workspace.selected_worktree_id.as_ref(),
                Some(&WorktreeId::new(&made))
            );
            assert_eq!(
                workspace.tabs_in(&WorktreeId::new(&made)).count(),
                0,
                "hook {post_create_hook:?}"
            );
        });
    }
}

#[test]
fn the_agent_asked_for_waits_for_the_post_create_hook_and_starts_out_of_view_once_it_ends() {
    for is_cancelled in [false, true] {
        let mut scratch = scratch();
        let gate = scratch.root.join("gate");
        scratch.set_own_hook(&shell_wait_for(&gate));
        let main = WorktreeId::new(&scratch.repository);
        scratch
            .cx
            .update(|cx| change(cx, |store| store.select_worktree(Some(&main))));
        let order = NewWorktree {
            selects: false,
            first_tab: FirstTab::Agent {
                id: "claude".to_owned(),
                task: Some("Fix the redirect".to_owned()),
            },
            ..scratch.order("feat")
        };

        let made = scratch.create_in_hand(order).id;
        scratch.cx.update(|cx| {
            assert_eq!(saved_workspace(cx).unwrap().tabs_in(&made).count(), 0);
        });
        if is_cancelled {
            scratch.cx.update(|cx| stages::cancel(&made, cx));
        } else {
            std::fs::write(&gate, "").unwrap();
        }
        scratch.until(|cx| cx.read(|cx| stage_of(&made, cx).is_none()));

        scratch.cx.update(|cx| {
            let workspace = saved_workspace(cx).unwrap();
            let tabs: Vec<_> = workspace.tabs_in(&made).collect();
            assert_eq!(tabs.len(), 1, "{is_cancelled}");
            let session = tabs[0].focused_session_id;
            let saved = workspace.sessions.iter().find(|it| it.id == session);
            assert_eq!(saved.unwrap().agent_id.as_deref(), Some("claude"));
            assert_eq!(
                pending_task_for_test(session, cx).as_deref(),
                Some("Fix the redirect")
            );
            assert_eq!(
                workspace.selected_worktree_id.as_ref(),
                Some(&WorktreeId::new(&main))
            );
        });
    }
}
