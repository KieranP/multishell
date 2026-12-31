use gpui::VisualTestContext;
use multishell_ui::metrics::HEADER_HEIGHT;

use super::*;
use crate::workspace_state::empty_store_for_test;

fn shows_new_project_button(store: WorkspaceStore) -> bool {
    let (cx, window) = window_over(store);
    let mut cx = VisualTestContext::from_window(window.into(), &cx);
    cx.run_until_parked();
    window
        .update(&mut cx, |workspace, window, cx| {
            assert!(workspace.detail_body(window, cx).is_some());
        })
        .unwrap();
    cx.debug_bounds("placeholder-new-project").is_some()
}

#[test]
fn with_nothing_selected_new_project_is_offered_only_where_there_is_no_project() {
    let (_folder, mut store) = store_with_one_project();
    store.select_worktree(None);
    assert!(!shows_new_project_button(store));

    let (_folder, empty) = empty_store_for_test();
    assert!(shows_new_project_button(empty));
}

#[test]
fn with_no_project_the_placeholder_stands_midway_down_the_detail() {
    let (_folder, empty) = empty_store_for_test();
    let (cx, window) = window_over(empty);
    let mut cx = VisualTestContext::from_window(window.into(), &cx);
    cx.simulate_resize(gpui::size(px(1000.0), px(840.0)));
    cx.run_until_parked();

    let button = cx.debug_bounds("placeholder-new-project").unwrap();

    let detail = 840.0 - HEADER_HEIGHT;
    let (middle, three_quarters_down) = (840.0 - detail / 2.0, 840.0 - detail / 4.0);
    assert!(button.top() > px(middle), "{button:?}");
    assert!(button.bottom() < px(three_quarters_down), "{button:?}");
    assert_eq!(button.size.height, px(24.0));
}
