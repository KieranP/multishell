use gpui::{Modifiers, VisualTestContext};
use multishell_platform::turn_keyboard_navigation_on_for_test;
use multishell_ui::metrics::PANEL_SIDE_INSET;

use super::*;
use crate::test_support::drawn_elements::bounds_of;

fn window_on(page: PanelPage, panel: &mut PanelWindow) -> VisualTestContext {
    panel.cx.update(|cx| set_page(page, cx));
    panel.cx.run_until_parked();
    VisualTestContext::from_window(panel.window.into(), &panel.cx)
}

#[test]
fn the_page_glyphs_start_as_far_in_as_the_toggle_ends() {
    let mut panel = panel_window();
    let mut visual = window_on(PanelPage::Files, &mut panel);

    let first = visual.debug_bounds("files-panel-page-0").unwrap();

    assert_eq!(f32::from(first.left()), PANEL_SIDE_INSET);
}

#[test]
fn clearing_the_filter_leaves_the_keyboard_where_it_was() {
    let mut panel = panel_window();
    let mut visual = window_on(PanelPage::Files, &mut panel);
    let field = panel.update(|panel, cx| {
        panel
            .filter_field
            .update(cx, |field, cx| field.set_text("a.rs", cx));
        panel.filter_field.clone()
    });
    let elsewhere = visual.update(|window, cx| {
        let elsewhere = cx.focus_handle();
        window.focus(&elsewhere, cx);
        elsewhere
    });

    let clear = visual.debug_bounds("clear-files-filter").unwrap();
    visual.simulate_click(clear.center(), Modifiers::none());
    visual.run_until_parked();

    visual.update(|window, cx| {
        assert_eq!(field.read(cx).text(), "");
        assert!(elsewhere.is_focused(window));
    });
}

#[test]
fn the_search_toggles_stand_closer_to_the_clear_button_than_the_text_does() {
    let mut panel = panel_window();
    panel.begin_search("foo");
    let mut visual = window_on(PanelPage::Search, &mut panel);

    let clear = visual.debug_bounds("clear-search").unwrap();
    let toggle = visual.debug_bounds("search-toggle Aa").unwrap();

    assert_eq!(f32::from(toggle.left() - clear.right()), 4.0);
}

#[test]
fn a_footer_too_long_for_the_panel_ends_inside_it() {
    let mut panel = panel_window();
    let mut visual = window_on(PanelPage::Search, &mut panel);
    panel.begin_search("foo");
    panel.land(
        "foo",
        found(&[("a.txt", 1)]).map(|results| TextSearchResults {
            match_count: 1_000_000_000_000_000_000,
            is_capped: true,
            ..results
        }),
    );
    let width = panel.update(|panel, _| panel.width);

    let summary = visual.debug_bounds("search-summary").unwrap();

    assert!(f32::from(summary.right()) <= width - PANEL_SIDE_INSET);
}

#[test]
fn a_long_file_name_is_cut_before_its_match_count_and_a_long_folder_before_its_name() {
    let mut panel = panel_window();
    let mut visual = window_on(PanelPage::Search, &mut panel);
    let long_name = format!("{}.rs", "long_name_".repeat(20));
    let deep_file = format!("{}main.rs", "folder/".repeat(30));
    panel.begin_search("foo");
    panel.land(
        "foo",
        found(&[(&long_name, 1), (&deep_file, 1), ("main.rs", 1)]),
    );
    let width = panel.update(|panel, _| panel.width);

    let file_rows = [0, 2, 4];
    let [long_count, deep_count, _] = file_rows.map(|row| {
        let selector = format!("search-match-count {row}");
        bounds_of(&selector, &mut visual).unwrap()
    });
    let [long_name, deep_name, bare_name] = file_rows.map(|row| {
        let selector = format!("search-file-name {row}");
        bounds_of(&selector, &mut visual).unwrap()
    });

    assert!(f32::from(long_count.right()) <= width);
    assert!(f32::from(deep_count.right()) <= width);
    assert!(long_name.right() <= long_count.left());
    assert_eq!(deep_name.size.width, bare_name.size.width);
}

#[test]
fn a_long_matched_line_ends_inside_its_row_with_keyboard_navigation_off_and_on() {
    for is_navigation_on in [false, true] {
        if is_navigation_on {
            turn_keyboard_navigation_on_for_test();
        }
        let mut panel = panel_window();
        let mut visual = window_on(PanelPage::Search, &mut panel);
        let mut results = found(&[("main.rs", 1)]).unwrap();
        results.files[0].hits[0].text = "foo ".repeat(200);
        panel.begin_search("foo");
        panel.land("foo", Ok(results));
        let width = panel.update(|panel, _| panel.width);

        let row = visual.debug_bounds("search-row 1").unwrap();
        let text = visual.debug_bounds("search-hit-text 1").unwrap();

        assert!(f32::from(row.right()) <= width);
        assert!(text.right() < row.right());
        assert!(row.top() <= text.top() && text.bottom() <= row.bottom());
    }
}
