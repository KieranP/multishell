//! Whether a create over real git opens a first tab in the window that selects it.

use gpui::App;
use multishell_core::model::worktree::WorktreeId;
use multishell_test_support::scratch::shell_wait_for;

use super::NewWorktree;
use super::hooks::HookWorktree;
use super::setup::run_post_create_hook;
use super::stages::{self, Stage, has_stage};
use crate::agent_launch::{FirstTab, expect_first_tab, pending_task_for_test};
use crate::hosts::Hosts;
use crate::test_support::scratch_project::scratch;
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
fn a_worktree_already_holding_a_tab_of_any_kind_opens_a_terminal_only_for_an_agent_asked_for() {
    let agent = FirstTab::Agent {
        id: "claude".to_owned(),
        task: None,
    };
    for (first_tab, terminals) in [(FirstTab::BySettings, 0), (agent, 1)] {
        for holds_a_file in [true, false] {
            let mut scratch = scratch();
            let gate = scratch.root.join("gate");
            scratch.set_own_hook(&shell_wait_for(&gate));
            scratch
                .cx
                .update(|cx| change(cx, |store| store.set_opens_terminal_on_create(true)));
            let order = NewWorktree {
                first_tab: first_tab.clone(),
                ..scratch.order("feat")
            };

            let made = scratch.create_in_hand(order).id;
            scratch.cx.update(|cx| {
                change(cx, |store| match holds_a_file {
                    true => store.open_file_tab("a.txt", &made).is_some(),
                    false => store.open_all_changes_tab(&made).is_some(),
                })
            });
            std::fs::write(&gate, "").unwrap();
            scratch.until(|cx| cx.read(|cx| !has_stage(&made, cx)));

            let opened = scratch
                .cx
                .read(|cx| saved_workspace(cx).unwrap().tabs_in(&made).count());
            assert_eq!(opened, terminals, "{first_tab:?}, file: {holds_a_file}");
        }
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
        scratch.until(|cx| cx.read(|cx| !has_stage(&made, cx)));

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

#[test]
fn a_hook_stopped_as_its_worktree_goes_leaves_the_setup_and_first_tab_of_one_made_again_there() {
    let mut scratch = scratch();
    let made = WorktreeId::new(scratch.create("feat"));
    let (runs, gate) = (scratch.root.join("runs"), scratch.root.join("gate"));
    scratch.set_own_hook(&format!(
        "echo ran >> {}; {}",
        runs.display(),
        shell_wait_for(&gate)
    ));
    let project = scratch.order("feat").project;
    let hooked = HookWorktree {
        folder: made.clone(),
        branch: "feat".to_owned(),
        port: None,
    };
    let begin_setup = |cx: &mut App| {
        let stage = Stage::PostCreateHook;
        stages::begin(&made, &project, stage, cx).unwrap()
    };
    let hook = scratch.cx.update(|cx| {
        change(cx, |store| store.set_opens_terminal_on_create(true));
        let setup = begin_setup(cx);
        let client = Hosts::client(None, cx).unwrap();
        let project = project.clone();
        cx.spawn(async move |cx| {
            run_post_create_hook(&project, &hooked, &setup, &client, cx).await;
        })
    });
    scratch.until(|_| runs.exists());

    scratch.cx.update(|cx| {
        stages::forget(std::slice::from_ref(&made), cx);
        let _setup = begin_setup(cx);
        expect_first_tab(&made, FirstTab::BySettings, cx);
    });
    scratch.finish(hook);

    scratch.cx.read(|cx| {
        assert!(has_stage(&made, cx));
        assert_eq!(saved_workspace(cx).unwrap().tabs_in(&made).count(), 0);
    });
}
