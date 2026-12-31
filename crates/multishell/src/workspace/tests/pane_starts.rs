use super::*;
use crate::dialogs::alert_words::terminal_not_started;
use crate::terminal::TerminalPaneEvent;

#[test]
fn a_copy_beside_the_running_one_starts_no_shell_for_its_saved_tabs() {
    let (_folder, mut store, tab) = store_with_a_tab();
    let session = tab.focused_session_id;
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let mut cx = TestAppContext::single();
    cx.update(crate::workspace_state::yield_to_running_copy);

    let window = open_window_over(store, &mut cx);
    cx.run_until_parked();

    let pane = window
        .update(&mut cx, |workspace, _, cx| {
            workspace.panes().read(cx).pane(session).cloned()
        })
        .unwrap();
    assert!(pane.is_none());
    let left = cx.update(|cx| saved_workspace(cx).unwrap().sessions.len());
    assert_eq!(left, 1);
}

#[test]
fn panes_that_cannot_start_close_and_the_first_one_says_why() {
    let (_folder, mut store) = store_with_one_project();
    let worktree = &WorktreeId::new(REPOSITORY);
    let sessions: Vec<PaneId> = (0..2)
        .map(|_| {
            store
                .open_tab(worktree, None, None)
                .unwrap()
                .focused_session_id
        })
        .collect();
    store.select_worktree(Some(worktree));
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let cannot_start = |cx: &mut TestAppContext, session: PaneId, reason: &str| {
        let event = TerminalPaneEvent::CouldNotStart(terminal_not_started(reason));
        update_pane(window, session, cx, |_, _, cx| cx.emit(event));
    };

    cannot_start(&mut cx, sessions[0], "no ptys left");
    cannot_start(&mut cx, sessions[1], "none again");
    cx.run_until_parked();

    let left = cx.update(|cx| saved_workspace(cx).unwrap().sessions.len());
    assert_eq!(left, 0);
    let (_, message) = cx.pending_prompt().unwrap();
    assert!(message.contains("no ptys left"), "{message}");
    cx.simulate_prompt_answer("OK");
    cx.run_until_parked();
    assert!(!cx.has_pending_prompt());
}
