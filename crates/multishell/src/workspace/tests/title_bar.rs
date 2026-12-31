use super::*;
use multishell_platform::count_title_bar_double_clicks_for_test;
use multishell_ui::metrics::HEADER_HEIGHT;

#[test]
fn the_header_carries_the_panels_toggle_only_where_the_panel_could_show() {
    let (_folder, mut store) = store_with_one_project();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    store.set_shows_files_panel(false);
    let (cx, window) = window_over(store);
    let mut visual = VisualTestContext::from_window(window.into(), &cx);
    visual.run_until_parked();
    assert!(
        visual
            .debug_bounds(crate::files_panel::PANEL_TOGGLE_SELECTOR)
            .is_some()
    );

    visual.update(|_, cx| {
        crate::worktrees::begin_stage_for_test(
            &WorktreeId::new(REPOSITORY),
            &ProjectId::new(REPOSITORY),
            crate::worktrees::Stage::PreDeleteHook,
            cx,
        );
    });
    visual.run_until_parked();

    assert_eq!(
        visual.debug_bounds(crate::files_panel::PANEL_TOGGLE_SELECTOR),
        None
    );
}

fn wide_window_on_the_repository(
    prepare: impl FnOnce(&mut WorkspaceStore),
) -> (TempDir, VisualTestContext) {
    let (folder, mut store) = store_with_one_project();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    prepare(&mut store);
    let (cx, window) = window_over(store);
    let visual = VisualTestContext::from_window(window.into(), &cx);
    visual.simulate_resize(gpui::size(px(1600.0), px(900.0)));
    visual.run_until_parked();
    (folder, visual)
}

fn in_header_band(x: f32) -> gpui::Point<Pixels> {
    gpui::point(px(x), px(HEADER_HEIGHT / 2.0))
}

const IN_SIDEBAR: f32 = 120.0;

const IN_DETAIL: f32 = 800.0;

#[test]
fn a_double_click_on_each_header_band_of_the_window_acts_as_one_on_a_title_bar() {
    let (_folder, mut visual) =
        wide_window_on_the_repository(|store| store.set_shows_files_panel(true));
    let count = visual.update(|_, cx| count_title_bar_double_clicks_for_test(cx));
    let left_of_the_panels_toggle = visual.debug_bounds("files-panel-toggle").unwrap().left();

    double_click(in_header_band(IN_SIDEBAR), &mut visual);
    assert_eq!(count.take(), 1, "the sidebar's");
    double_click(in_header_band(IN_DETAIL), &mut visual);
    assert_eq!(count.take(), 1, "the worktree's");
    double_click(
        in_header_band(f32::from(left_of_the_panels_toggle) - 10.0),
        &mut visual,
    );
    assert_eq!(count.take(), 1, "the Files panel's");
    visual.update(|_, cx| change(cx, |store| store.select_worktree(None)));
    visual.run_until_parked();
    double_click(in_header_band(IN_DETAIL), &mut visual);
    assert_eq!(count.take(), 1, "the clear band with no worktree selected");
    visual.update(|_, cx| agents::set_board_shown(true, cx));
    visual.run_until_parked();
    double_click(in_header_band(IN_DETAIL), &mut visual);
    assert_eq!(count.take(), 1, "the Agents Dashboard's");
}

#[test]
fn a_single_click_on_a_header_band_and_a_double_click_under_it_leave_the_window_alone() {
    let (_folder, mut visual) = wide_window_on_the_repository(|_| ());
    let count = visual.update(|_, cx| count_title_bar_double_clicks_for_test(cx));

    visual.simulate_click(in_header_band(IN_DETAIL), gpui::Modifiers::none());
    double_click(
        gpui::point(px(IN_DETAIL), px(HEADER_HEIGHT + 5.0)),
        &mut visual,
    );

    assert_eq!(count.get(), 0);
}

#[test]
fn a_double_click_on_a_button_in_a_header_band_leaves_the_window_alone() {
    for (shows_files_panel, shows_board, button) in [
        (false, false, "filter-projects"),
        (false, false, "files-panel-toggle"),
        (true, false, "files-panel-toggle"),
        (true, false, "files-panel-page-1"),
        (false, true, "show-all-terminals"),
    ] {
        let (_folder, mut visual) =
            wide_window_on_the_repository(|store| store.set_shows_files_panel(shows_files_panel));
        visual.update(|_, cx| agents::set_board_shown(shows_board, cx));
        visual.run_until_parked();
        let count = visual.update(|_, cx| count_title_bar_double_clicks_for_test(cx));
        let bounds = visual.debug_bounds(button).unwrap();

        double_click(bounds.center(), &mut visual);

        assert_eq!(count.get(), 0, "{button}");
    }
}

#[test]
fn a_double_click_on_a_panels_edge_in_a_header_band_leaves_the_window_alone() {
    let files_panel_edge = 1600.0 - INITIAL_PANEL_WIDTH;
    for beside_an_edge in [
        INITIAL_SIDEBAR_WIDTH - 2.0,
        INITIAL_SIDEBAR_WIDTH + 2.0,
        files_panel_edge - 2.0,
        files_panel_edge + 2.0,
    ] {
        let (_folder, mut visual) =
            wide_window_on_the_repository(|store| store.set_shows_files_panel(true));
        let count = visual.update(|_, cx| count_title_bar_double_clicks_for_test(cx));

        double_click(in_header_band(beside_an_edge), &mut visual);

        assert_eq!(count.get(), 0, "{beside_an_edge}");
    }
}
