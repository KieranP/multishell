use super::*;
use crate::test_support::drawn_elements::click;

#[test]
fn showing_a_pane_in_a_collapsed_project_expands_it() {
    let (_folder, mut store, tab) = store_with_a_tab();
    let pane = tab.focused_session_id;
    store.set_expanded(&ProjectId::new(REPOSITORY), false);
    let (mut cx, window) = window_over(store);

    window
        .update(&mut cx, |workspace, _, cx| {
            workspace.show_pane(pane, cx).alert_if_refused(cx);
        })
        .unwrap();

    let is_expanded = cx.update(|cx| saved_workspace(cx).unwrap().projects[0].is_expanded);
    assert!(is_expanded);
}

#[test]
fn showing_a_pane_in_a_hidden_worktree_opens_the_hidden_section() {
    let (_folder, mut store) = store_with_one_project();
    let pane = store
        .open_tab(&WorktreeId::new(FEATURE), None, None)
        .unwrap()
        .focused_session_id;
    store.set_hidden(&WorktreeId::new(FEATURE), true);
    let (mut cx, window) = window_over(store);
    let sidebar = window
        .update(&mut cx, |workspace, _, _| workspace.sidebar.clone())
        .unwrap();
    let listed = sidebar.read_with(&cx, |sidebar, cx| sidebar.listed_for_test(cx));
    assert_eq!(listed, [WorktreeId::new(REPOSITORY)]);

    window
        .update(&mut cx, |workspace, _, cx| {
            workspace.show_pane(pane, cx).alert_if_refused(cx);
        })
        .unwrap();

    let listed = sidebar.read_with(&cx, |sidebar, cx| sidebar.listed_for_test(cx));
    assert_eq!(listed, [REPOSITORY, FEATURE].map(WorktreeId::new));
}

#[test]
fn showing_a_tab_in_a_collapsed_project_expands_it() {
    let (_folder, mut store) = store_with_one_project();
    let tab = store
        .open_tab(&WorktreeId::new(FEATURE), None, None)
        .unwrap()
        .id;
    store.set_expanded(&ProjectId::new(REPOSITORY), false);
    let (mut cx, window) = window_over(store);

    window
        .update(&mut cx, |workspace, _, cx| {
            workspace.show_tab(tab, cx).alert_if_refused(cx);
        })
        .unwrap();

    assert!(cx.read(|cx| saved_workspace(cx).unwrap().projects[0].is_expanded));
}

#[test]
fn going_to_a_row_the_filter_lists_leaves_its_project_collapsed_once_the_filter_goes() {
    let (_folder, mut store) = store_with_one_project();
    let pane = store
        .open_tab(&WorktreeId::new(FEATURE), None, None)
        .unwrap()
        .focused_session_id;
    store.set_expanded(&ProjectId::new(REPOSITORY), false);
    let (mut cx, window) = window_over(store);
    let feature = WorktreeId::new(FEATURE);
    let repository = ProjectId::new(REPOSITORY);

    let sidebar = window
        .update(&mut cx, |workspace, _, _| workspace.sidebar.clone())
        .unwrap();
    let filter = |text: &str, cx: &mut TestAppContext| {
        window
            .update(cx, |_, window, cx| {
                sidebar.update(cx, |it, cx| it.set_filter_text(text, window, cx));
            })
            .unwrap();
    };
    let rows = |cx: &TestAppContext| sidebar.read_with(cx, |it, cx| it.listed_for_test(cx));

    for goes_there in ["pane", "worktree", "rename"] {
        filter("feat", &mut cx);
        sidebar.update(&mut cx, |it, cx| it.set_expanded(&repository, false, cx));
        assert!(rows(&cx).is_empty(), "{goes_there}");

        window
            .update(&mut cx, |workspace, window, cx| match goes_there {
                "pane" => workspace.show_pane(pane, cx).alert_if_refused(cx),
                "worktree" => workspace.show_worktree(&feature, cx).alert_if_refused(cx),
                _ => sidebar.update(cx, |it, cx| it.rename_for_test(&feature, window, cx)),
            })
            .unwrap();
        let text = sidebar.read_with(&cx, |it, _| it.filter_text_for_test().to_owned());
        assert_eq!(text, "feat", "{goes_there}");
        assert_eq!(rows(&cx), std::slice::from_ref(&feature), "{goes_there}");
        filter("", &mut cx);

        assert!(rows(&cx).is_empty(), "{goes_there}");
    }
}

#[test]
fn a_project_removed_and_added_again_comes_back_with_its_hidden_section_collapsed() {
    let (_folder, store) = store_with_one_project();
    let (mut cx, window) = window_over(store);
    let repository = ProjectId::new(REPOSITORY);
    let sidebar = window
        .update(&mut cx, |workspace, _, _| workspace.sidebar.clone())
        .unwrap();
    let add_with_a_hidden_row = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            change(cx, |store| {
                store.add_project(Path::new(REPOSITORY), None);
                store.replace_worktrees(
                    listed(true),
                    &ProjectId::new(REPOSITORY),
                    &BTreeSet::new(),
                );
                store.set_hidden(&WorktreeId::new(FEATURE), true);
            });
        });
    };
    add_with_a_hidden_row(&mut cx);
    sidebar.update(&mut cx, |sidebar, cx| {
        sidebar.set_hidden_section_expanded(&repository, true, cx);
        assert_eq!(sidebar.listed_for_test(cx).len(), 2);
    });

    cx.update(|cx| crate::projects::remove_project(&repository, cx));
    add_with_a_hidden_row(&mut cx);

    let rows = sidebar.read_with(&cx, |sidebar, cx| sidebar.listed_for_test(cx));
    assert_eq!(rows, [WorktreeId::new(REPOSITORY)]);
}

#[test]
fn typing_in_the_filter_narrows_the_rows_and_showing_a_pane_it_left_out_clears_it() {
    let (_folder, mut store) = store_with_one_project();
    let pane = store
        .open_tab(&WorktreeId::new(FEATURE), None, None)
        .unwrap()
        .focused_session_id;
    let (mut cx, window) = window_over(store);
    let sidebar = window
        .update(&mut cx, |workspace, _, _| workspace.sidebar.clone())
        .unwrap();
    window
        .update(&mut cx, |_, window, cx| {
            window.activate_window();
            sidebar.update(cx, |sidebar, cx| sidebar.open_filter_for_test(window, cx));
        })
        .unwrap();
    let mut visual = VisualTestContext::from_window(window.into(), &cx);
    visual.run_until_parked();

    visual.simulate_input("main");

    let listed = sidebar.read_with(&visual, |sidebar, cx| sidebar.listed_for_test(cx));
    assert_eq!(listed, [WorktreeId::new(REPOSITORY)]);
    window
        .update(&mut visual, |workspace, _, cx| {
            workspace.show_pane(pane, cx).alert_if_refused(cx);
        })
        .unwrap();
    let text = sidebar.read_with(&visual, |sidebar, _| {
        sidebar.filter_text_for_test().to_owned()
    });
    assert_eq!(text, "");
}

#[test]
fn clicking_the_selected_row_with_the_filter_open_gives_the_keyboard_back_to_its_tabs() {
    let (_folder, mut store, _tab) = store_with_a_tab();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    let sidebar = window
        .update(&mut cx, |workspace, _, _| workspace.sidebar.clone())
        .unwrap();
    let mut visual = VisualTestContext::from_window(window.into(), &cx);
    visual.run_until_parked();
    window
        .update(&mut visual, |_, window, cx| {
            window.activate_window();
            sidebar.update(cx, |sidebar, cx| sidebar.open_filter_for_test(window, cx));
        })
        .unwrap();
    visual.run_until_parked();

    click(&format!("worktree-row {REPOSITORY}"), &mut visual);

    let has_keyboard = window
        .update(&mut visual, |workspace, window, cx| {
            let area = workspace
                .tab_areas
                .get(&WorktreeId::new(REPOSITORY))
                .unwrap();
            area.focus_handle(cx).contains_focused(window, cx)
        })
        .unwrap();
    assert!(has_keyboard);
}
