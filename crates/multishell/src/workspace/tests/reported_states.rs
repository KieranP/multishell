use super::*;
use multishell_daemon::StateDetail;
use multishell_daemon::StateNews;
use multishell_daemon::WorktreeStateEvent;

#[test]
fn a_worktrees_reported_state_goes_with_the_worktree() {
    let (_folder, store) = store_with_one_project();
    let (cx, _window) = window_over(store);
    let state =
        |cx: &TestAppContext| cx.read(|cx| agents::worktree_state(&WorktreeId::new(FEATURE), cx));

    cx.update(|cx| {
        agents::take_worktree_event_for_test(
            WorktreeStateEvent::Changed {
                worktree: PathBuf::from(FEATURE),
                state: Some(SessionState::Waiting),
                detail: StateDetail::default(),
            },
            cx,
        );
    });
    assert_eq!(state(&cx), Some(SessionState::Waiting));

    cx.update(|cx| {
        change(cx, |store| {
            store.replace_worktrees(listed(false), &ProjectId::new(REPOSITORY), &BTreeSet::new());
        });
    });
    cx.run_until_parked();
    cx.update(|cx| {
        change(cx, |store| {
            store.replace_worktrees(listed(true), &ProjectId::new(REPOSITORY), &BTreeSet::new());
        });
    });
    cx.run_until_parked();

    assert_eq!(state(&cx), None);
}

#[test]
fn an_auto_rename_failure_goes_with_its_worktree() {
    let (_folder, store) = store_with_one_project();
    let (cx, _window) = window_over(store);
    let has_state = |cx: &TestAppContext| {
        cx.read(|cx| crate::worktrees::auto_rename_state(&WorktreeId::new(FEATURE), cx).is_some())
    };

    cx.update(|cx| {
        crate::worktrees::set_auto_rename_state_for_test(
            &WorktreeId::new(FEATURE),
            crate::worktrees::AutoRenameState::Failed("no name".to_owned()),
            cx,
        );
    });
    assert!(has_state(&cx));

    cx.update(|cx| {
        change(cx, |store| {
            store.replace_worktrees(listed(false), &ProjectId::new(REPOSITORY), &BTreeSet::new());
        });
    });
    cx.run_until_parked();

    assert!(!has_state(&cx));
}

#[test]
fn a_finish_after_a_run_in_one_batch_does_not_keep_the_earlier_finishs_runtime() {
    let (_folder, mut store, tab) = store_with_a_tab();
    let pane = tab.focused_session_id;
    store.set_shows_all_terminals(true);
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let summary = |state| SessionSummary {
        state: Some(state),
        ..SessionSummary::default()
    };
    let apply = |cx: &mut TestAppContext, updates: Vec<SessionUpdate>| {
        update_pane(window, pane, cx, |pane, _, cx| {
            pane.apply_for_test(updates, cx)
        });
        cx.run_until_parked();
    };
    let runtime = |cx: &mut TestAppContext| {
        let shown = window.update(cx, |workspace, _, cx| {
            workspace.update_board(cx);
            let columns = &workspace.board.read(cx).board_for_test().columns;
            let mut cards = columns.iter().flat_map(|column| &column.cards);
            cards.next().unwrap().runtime
        });
        shown.unwrap()
    };

    apply(
        &mut cx,
        vec![
            SessionUpdate::Changed(summary(SessionState::Done)),
            SessionUpdate::News(StateNews {
                state: SessionState::Done,
                message: None,
                duration: Some(Duration::from_secs(180)),
                is_silent: false,
                asks_question: false,
            }),
        ],
    );
    assert_eq!(runtime(&mut cx), Some(Duration::from_secs(180)));

    apply(
        &mut cx,
        vec![
            SessionUpdate::Changed(summary(SessionState::Running)),
            SessionUpdate::Changed(summary(SessionState::Done)),
        ],
    );

    assert_eq!(runtime(&mut cx), None);
}

#[test]
fn a_reconnected_host_is_told_the_seen_worktree_again_and_another_host_is_not() {
    let (_folder, store) = store_with_one_project();
    let (mut cx, window) = window_over(store);
    let worktree = WorktreeId::new(REPOSITORY);
    let seen_on = |cx: &mut TestAppContext, host: Option<&str>| {
        window
            .update(cx, |workspace, _, _| {
                workspace.seen_worktree = Some((host.map(str::to_owned), worktree.clone()));
            })
            .unwrap();
    };
    let seen = |cx: &mut TestAppContext| {
        window
            .update(cx, |workspace, _, _| workspace.seen_worktree.clone())
            .unwrap()
    };

    seen_on(&mut cx, Some("box"));
    cx.update(|cx| host_reconnected("box", cx));
    let after_its_reconnect = seen(&mut cx);
    seen_on(&mut cx, Some("other"));
    cx.update(|cx| host_reconnected("box", cx));
    let after_another_reconnect = seen(&mut cx);

    assert_eq!(after_its_reconnect, None);
    assert_eq!(
        after_another_reconnect,
        Some((Some("other".to_owned()), worktree.clone()))
    );
}

#[test]
fn a_split_tabs_dot_shows_its_most_urgent_pane_and_not_only_the_focused_one() {
    let (_folder, mut store, tab) = store_with_a_tab();
    let unfocused = store
        .split_pane(tab.focused_session_id, SplitAxis::Horizontal, None, false)
        .unwrap();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let tab = store.workspace().tab(tab.id).unwrap().clone();
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();

    let mut dot_once = |pane, state| {
        let summary = SessionSummary {
            state: Some(state),
            ..SessionSummary::default()
        };
        hear_summary_in(window, pane, summary, &mut cx);
        window
            .read_with(&cx, |workspace, cx| {
                workspace.panes().read(cx).state_of_tab(&tab)
            })
            .unwrap()
    };

    let waiting = Some(SessionState::Waiting);
    assert_eq!(dot_once(unfocused, SessionState::Waiting), waiting);
    assert_eq!(
        dot_once(tab.focused_session_id, SessionState::Running),
        waiting
    );
}
