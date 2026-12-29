use super::*;
use multishell_core::model::tabs::FileTab;

#[test]
fn a_helper_search_answers_for_the_worktree_it_asked_after_another_comes_into_view() {
    let (_folder, mut store) = store_with_one_project();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let query = multishell_git::TextSearchQuery {
        text: "widget".to_owned(),
        ..Default::default()
    };

    let (asked, mut waiting) = window
        .update(&mut cx, |workspace, _, cx| {
            workspace
                .files_panel
                .update(cx, |panel, cx| panel.search_now(query, cx))
        })
        .unwrap()
        .unwrap();
    cx.update(|cx| {
        change(cx, |store| {
            store.select_worktree(Some(&WorktreeId::new(FEATURE)))
        })
    });
    cx.run_until_parked();

    let in_view = window
        .update(&mut cx, |workspace, _, cx| {
            workspace.files_panel.read(cx).worktree().cloned()
        })
        .unwrap();
    assert_eq!(in_view, Some(WorktreeId::new(FEATURE)));
    assert_eq!(asked, WorktreeId::new(REPOSITORY));
    assert!(waiting.try_recv().is_ok());
}

#[test]
fn a_searched_files_find_bar_takes_the_keyboard_only_in_the_worktree_in_view() {
    let (_folder, mut store, _tab) = store_with_a_tab();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let open_searched_file_then_type = |worktree: &str, cx: &mut TestAppContext| {
        let worktree = WorktreeId::new(worktree);
        let go_to = crate::files::GoTo {
            line: 3,
            found: Some(crate::files::LineMatch {
                text: "foo".to_owned(),
                column: 0,
            }),
        };
        window
            .update(cx, |workspace, window, cx| {
                window.activate_window();
                workspace.show_file_tab(&worktree, "b.txt", Some(go_to), window, cx);
            })
            .unwrap();
        cx.run_until_parked();
        let had_keyboard = window
            .update(cx, |workspace, window, cx| {
                let area = workspace
                    .tab_areas
                    .get(&WorktreeId::new(REPOSITORY))
                    .unwrap();
                area.focus_handle(cx).contains_focused(window, cx)
            })
            .unwrap();
        VisualTestContext::from_window(window.into(), cx).simulate_input("x");
        let find_text = window
            .update(cx, |workspace, _, cx| {
                let file_tabs = &saved_workspace(cx).unwrap().file_tabs;
                let is_searched = |tab: &&FileTab| tab.worktree_id == worktree;
                let tab = file_tabs.iter().find(is_searched).unwrap().id;
                let area = workspace.tab_areas.get(&worktree).unwrap().read(cx);
                let view = area.file_tab(tab).unwrap().read(cx);
                view.find_bar_report(cx).unwrap().text
            })
            .unwrap();
        (had_keyboard, find_text)
    };

    assert_eq!(
        open_searched_file_then_type(FEATURE, &mut cx),
        (true, "foo".to_owned())
    );
    assert_eq!(
        open_searched_file_then_type(REPOSITORY, &mut cx),
        (true, "foox".to_owned())
    );
}
