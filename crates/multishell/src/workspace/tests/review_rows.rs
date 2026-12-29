use super::*;
use multishell_core::model::review_comment::ReviewComment;

fn comment_on(path: &str) -> ReviewComment {
    crate::review_comments::comment_for_test(path, 1, "a", "Guard it.")
}

#[test]
fn a_review_row_shows_its_card_in_all_changes_where_that_is_in_front_and_else_in_its_files_tab() {
    let (folder, mut store) = store_with_one_project();
    let repository = WorktreeId::new(REPOSITORY);
    store.select_worktree(Some(&repository));
    let all_changes = store.open_all_changes_tab(&repository).unwrap().id;
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let view = window
        .update(&mut cx, |workspace, _, cx| {
            let area = workspace.tab_areas.get(&repository).unwrap().read(cx);
            area.all_changes_tab(all_changes).unwrap().clone()
        })
        .unwrap();
    let mut visual = VisualTestContext::from_window(window.into(), &cx);
    crate::files::open_all_changes_composer_for_test(&view, &mut visual);
    let (listed, unlisted) = (comment_on("f000.rs"), comment_on("gone.rs"));
    let (listed_id, unlisted_id) = (listed.id, unlisted.id);
    cx.update(|cx| {
        crate::review_comments::set_comments_for_test(folder.path().join("reviews"), cx);
        crate::review_comments::change_comments(&repository, cx, |it| {
            it.extend([listed, unlisted]);
        });
    });
    let show = |comment, cx: &mut TestAppContext| {
        window
            .update(cx, |workspace, window, cx| {
                workspace.show_review_comment(&repository, comment, window, cx);
                let selected = crate::review_comments::selected_comment(&repository, cx);
                assert_eq!(selected, Some(comment));
            })
            .unwrap();
        cx.run_until_parked();
        cx.update(|cx| {
            let saved = saved_workspace(cx).unwrap();
            let shown = saved.focused_group(&repository).unwrap().shown_tab_id;
            let file = saved.file_tabs.iter().find(|tab| Some(tab.id) == shown);
            file.map(|tab| tab.path.clone())
        })
    };

    assert_eq!(show(listed_id, &mut cx), None);
    assert_eq!(show(unlisted_id, &mut cx).as_deref(), Some("gone.rs"));
    assert_eq!(show(listed_id, &mut cx).as_deref(), Some("f000.rs"));
}

#[test]
fn a_tabs_title_counts_the_comments_to_send_on_what_it_shows() {
    let (folder, mut store) = store_with_one_project();
    let repository = WorktreeId::new(REPOSITORY);
    store.select_worktree(Some(&repository));
    store.open_all_changes_tab(&repository).unwrap();
    store.open_file_tab("a.rs", &repository).unwrap();
    let (cx, window) = window_over(store);
    cx.update(|cx| {
        crate::review_comments::set_comments_for_test(folder.path().join("reviews"), cx);
        crate::review_comments::change_comments(&repository, cx, |it| {
            it.extend([comment_on("a.rs"), comment_on("b.rs"), comment_on("b.rs")]);
        });
    });
    let mut visual = VisualTestContext::from_window(window.into(), &cx);
    visual.run_until_parked();

    for (tab, count) in [
        ("tab a.rs", "review-count 1"),
        ("tab All Changes", "review-count 3"),
    ] {
        let tab = visual.debug_bounds(tab).unwrap();
        let count = visual.debug_bounds(count).unwrap();
        assert!(tab.contains(&count.center()));
    }
}
