use gpui::{Modifiers, VisualTestContext};

use super::*;
use crate::metrics::PANEL_SIDE_INSET;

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
