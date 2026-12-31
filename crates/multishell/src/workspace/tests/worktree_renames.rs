use super::*;

#[test]
fn clicking_into_the_rename_field_of_an_unselected_worktree_keeps_it_open() {
    let (_folder, mut store) = store_with_one_project();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let feature = WorktreeId::new(FEATURE);
    let sidebar = window
        .update(&mut cx, |workspace, _, _| workspace.sidebar.clone())
        .unwrap();
    window
        .update(&mut cx, |_, window, cx| {
            window.activate_window();
            sidebar.update(cx, |sidebar, cx| {
                sidebar.rename_for_test(&feature, window, cx)
            });
        })
        .unwrap();
    let mut visual = VisualTestContext::from_window(window.into(), &cx);
    visual.run_until_parked();
    let field = visual
        .debug_bounds(crate::sidebar::NAME_FIELD_SELECTOR)
        .unwrap();

    visual.simulate_click(field.center(), gpui::Modifiers::none());

    let renaming = sidebar.read_with(&visual, |sidebar, _| {
        sidebar.worktree_being_renamed().cloned()
    });
    assert_eq!(renaming, Some(WorktreeId::new(&feature)));
    let selected = visual.update(|_, cx| saved_workspace(cx).unwrap().selected_worktree_id.clone());
    assert_eq!(selected, Some(WorktreeId::new(REPOSITORY)));
}

#[test]
fn renaming_a_hidden_worktree_opens_all_that_hides_its_row_and_clears_only_a_filter_missing_it() {
    for (filter, is_expanded, filter_after) in [
        ("", true, ""),
        ("", false, ""),
        ("feat", true, "feat"),
        ("matches-no-row", true, ""),
    ] {
        let (_folder, mut store) = store_with_one_project();
        let (repository, feature) = (PathBuf::from(REPOSITORY), PathBuf::from(FEATURE));
        store.set_hidden(&WorktreeId::new(&feature), true);
        store.set_expanded(&ProjectId::new(&repository), is_expanded);
        let (mut cx, window) = window_over(store);

        let mut in_sidebar = |change: &dyn Fn(&mut Sidebar, &mut Window, &mut Context<Sidebar>)| {
            let sidebar = window
                .update(&mut cx, |workspace, window, cx| {
                    let sidebar = workspace.sidebar.clone();
                    sidebar.update(cx, |sidebar, cx| change(sidebar, window, cx));
                    sidebar
                })
                .unwrap();
            sidebar.read_with(&cx, |sidebar, cx| {
                let is_listed = sidebar
                    .listed_for_test(cx)
                    .contains(&WorktreeId::new(&feature));
                (is_listed, sidebar.filter_text_for_test().to_owned())
            })
        };

        let filtered = in_sidebar(&|sidebar, window, cx| {
            sidebar.set_filter_text(filter, window, cx);
        });
        assert_eq!(filtered, (false, filter.to_owned()));
        let renaming = in_sidebar(&|sidebar, window, cx| {
            sidebar.rename_for_test(&WorktreeId::new(&feature), window, cx);
        });
        assert_eq!(renaming, (true, filter_after.to_owned()), "{is_expanded}");
    }
}

#[test]
fn hiding_a_projects_first_worktree_collapses_its_hidden_section_and_ends_that_rows_rename() {
    let (_folder, mut store) = store_with_one_project();
    store.set_hidden(&WorktreeId::new(FEATURE), true);
    let (mut cx, window) = window_over(store);
    let feature = WorktreeId::new(FEATURE);
    let sidebar = window
        .update(&mut cx, |workspace, window, cx| {
            let sidebar = workspace.sidebar.clone();
            sidebar.update(cx, |sidebar, cx| {
                sidebar.reveal(&feature, cx);
                sidebar.rename_for_test(&feature, window, cx);
            });
            workspace.set_worktree_hidden(&feature, true, cx);
            sidebar
        })
        .unwrap();
    let rename_and_rows = |cx: &TestAppContext| {
        sidebar.read_with(cx, |sidebar, cx| {
            let renamed = sidebar.worktree_being_renamed().cloned();
            (renamed, sidebar.listed_for_test(cx))
        })
    };
    let both = vec![WorktreeId::new(REPOSITORY), feature.clone()];
    assert_eq!(rename_and_rows(&cx), (Some(feature.clone()), both.clone()));

    let mut set_hidden = |is_hidden| {
        window
            .update(&mut cx, |workspace, _, cx| {
                workspace.set_worktree_hidden(&feature, is_hidden, cx)
            })
            .unwrap();
        rename_and_rows(&cx)
    };
    assert_eq!(set_hidden(false), (Some(feature.clone()), both));
    assert_eq!(set_hidden(true), (None, vec![WorktreeId::new(REPOSITORY)]));
}
