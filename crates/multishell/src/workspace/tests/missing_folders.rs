use super::*;
use crate::quick_switcher::QuickSwitcherEvent;
use crate::worktrees::answer_folder_checks_for_test;

fn selected_worktree_of(cx: &mut TestAppContext) -> Option<WorktreeId> {
    cx.update(|cx| saved_workspace(cx).unwrap().selected_worktree_id.clone())
}

#[test]
fn every_way_to_a_worktree_whose_folder_is_missing_is_refused_with_an_alert() {
    let (_folder, mut store) = store_with_one_project();
    let there = store
        .open_tab(&WorktreeId::new(FEATURE), None, None)
        .unwrap();
    store
        .open_tab(&WorktreeId::new(REPOSITORY), None, None)
        .unwrap();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.update(|cx| lose_folder_for_test(FEATURE, cx));
    let feature = WorktreeId::new(FEATURE);
    type Way = (
        &'static str,
        Box<dyn Fn(&mut Workspace, &mut Window, &mut Context<Workspace>)>,
    );
    let row = feature.clone();
    let (notified, switched) = (feature.clone(), feature);
    let (tab, pane) = (there.id, there.focused_session_id);
    let ways: [Way; 5] = [
        (
            "row",
            Box::new(move |workspace, _, cx| {
                workspace
                    .sidebar
                    .update(cx, |sidebar, cx| sidebar.show_worktree_row(&row, cx));
            }),
        ),
        (
            "notification",
            Box::new(move |workspace, _, cx| {
                workspace.show_worktree(&notified, cx).alert_if_refused(cx);
            }),
        ),
        (
            "tab",
            Box::new(move |workspace, _, cx| {
                workspace.show_tab(tab, cx).alert_if_refused(cx);
            }),
        ),
        (
            "pane",
            Box::new(move |workspace, _, cx| {
                workspace.show_pane(pane, cx).alert_if_refused(cx);
            }),
        ),
        (
            "switcher",
            Box::new(move |workspace, window, cx| {
                let target = SwitcherTarget::Worktree(switched.clone());
                workspace.show_quick_switcher(None, window, cx);
                let switcher = workspace.quick_switcher().unwrap().clone();
                switcher.update(cx, |_, cx| cx.emit(QuickSwitcherEvent::Chose(target)));
            }),
        ),
    ];

    for (way, go) in ways {
        window
            .update(&mut cx, |workspace, window, cx| go(workspace, window, cx))
            .unwrap();
        cx.run_until_parked();

        assert_eq!(
            selected_worktree_of(&mut cx),
            Some(WorktreeId::new(REPOSITORY)),
            "{way}"
        );
        let (title, message) = cx.pending_prompt().unwrap_or_else(|| panic!("{way}"));
        assert_eq!(title, "Worktree directory is missing", "{way}");
        assert!(message.contains(FEATURE), "{way}: {message}");
        cx.simulate_prompt_answer("OK");
        cx.run_until_parked();
    }
}

#[test]
fn a_folder_that_does_not_answer_in_a_second_is_refused_and_not_asked_again_until_it_does() {
    let (_folder, mut store) = store_with_one_project();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    let (wake, waking) = tokio::sync::watch::channel(false);
    let asked = std::rc::Rc::new(std::cell::Cell::new(0));
    let counted = asked.clone();
    cx.update(|cx| {
        answer_folder_checks_for_test(
            move |_| {
                counted.set(counted.get() + 1);
                let mut waking = waking.clone();
                Box::pin(async move { waking.wait_for(|is_awake| *is_awake).await.is_ok() })
            },
            cx,
        );
    });
    let click = |cx: &mut TestAppContext| {
        window
            .update(cx, |workspace, _, cx| {
                workspace.sidebar.update(cx, |sidebar, cx| {
                    sidebar.show_worktree_row(&WorktreeId::new(FEATURE), cx);
                });
            })
            .unwrap();
        cx.run_until_parked();
    };

    for _ in 0..2 {
        click(&mut cx);
        let (title, _) = cx.pending_prompt().unwrap();
        assert_eq!(title, "Worktree directory is not answering");
        cx.simulate_prompt_answer("OK");
        cx.run_until_parked();
    }
    assert_eq!(asked.get(), 1);

    wake.send(true).unwrap();
    cx.run_until_parked();
    click(&mut cx);

    assert_eq!(asked.get(), 2);
    assert_eq!(
        selected_worktree_of(&mut cx),
        Some(WorktreeId::new(FEATURE))
    );
}
