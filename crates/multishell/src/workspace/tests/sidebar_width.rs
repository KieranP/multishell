use super::*;
use crate::sidebar::sidebar_width_range;

fn sidebar_width_after_double_clicking_its_edge(longest_branch: &str) -> f32 {
    let (_folder, mut store) = store_with_one_project();
    let mut worktrees = listed(true);
    worktrees[1].branch = Some(longest_branch.to_owned());
    store.replace_worktrees(worktrees, &ProjectId::new(REPOSITORY), &BTreeSet::new());
    let (cx, window) = window_over(store);
    let mut visual = VisualTestContext::from_window(window.into(), &cx);
    visual.simulate_resize(gpui::size(px(1600.0), px(900.0)));
    visual.run_until_parked();
    let edge = gpui::point(
        px(INITIAL_SIDEBAR_WIDTH + HAIRLINE_THICKNESS / 2.0),
        px(400.0),
    );

    double_click(edge, &mut visual);

    cx.read(|cx| window.read(cx).unwrap().sidebar_width)
}

#[test]
fn a_double_click_on_the_sidebars_edge_widens_it_to_a_long_name_and_narrows_it_to_short_ones() {
    let initial = INITIAL_SIDEBAR_WIDTH;

    let long = sidebar_width_after_double_clicking_its_edge("feature/a-branch-name-of-some-length");
    let short = sidebar_width_after_double_clicking_its_edge("a");

    assert!(long > initial, "{long}");
    assert!(short < initial, "{short}");
}

#[test]
fn a_name_too_long_for_the_window_leaves_the_sidebar_at_its_widest() {
    let width = sidebar_width_after_double_clicking_its_edge(&"long-name-".repeat(40));

    assert_eq!(width, *sidebar_width_range(1600.0, 0.0).end());
}
