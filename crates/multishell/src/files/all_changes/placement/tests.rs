use multishell_core::model::worktree::WorktreeId;
use std::sync::Arc;

use gpui::{Entity, TestAppContext, VisualTestContext};
use multishell_core::model::review_comment::{DiffSide, ReviewComment};
use multishell_core::model::settings::ChangeScope;
use multishell_core::shared::cycle_direction::CycleDirection;

use super::super::super::diff::diff_rows::tests::patched_rows;
use super::super::super::diff_view::row_height;
use super::super::super::review::HostsReviewCards;
use super::super::super::review::test_support::{WORKTREE, add_comment_on, list_the_worktree};
use super::super::file_header::HEADER_HEIGHT;
use super::super::tests::{added_rows, path, tab_of};
use super::super::{AllChangesTab, Content, Item};
use crate::review_comments::change_comments;

/// Two changes six unchanged rows apart, too few to fold: rows 0 to 39 and 46 to 105.
fn two_changes() -> Content {
    let added = |count| std::iter::repeat_n("+line", count);
    let lines: Vec<&str> = added(40)
        .chain(std::iter::repeat_n(" kept", 6))
        .chain(added(60))
        .collect();
    Content::Rows(Arc::new(patched_rows(&lines)))
}

fn many_rows() -> Content {
    added_rows(&["line"; 120])
}

fn step(direction: CycleDirection, view: &Entity<AllChangesTab>, cx: &mut VisualTestContext) {
    view.update(cx, |view, cx| view.step_change(direction, cx));
    cx.run_until_parked();
}

/// How far below the list's top `item` is drawn.
fn below_the_top(
    item: Item,
    view: &Entity<AllChangesTab>,
    cx: &mut VisualTestContext,
) -> Option<f32> {
    view.read_with(cx, |view, _| {
        let index = view.items.iter().position(|it| *it == item)?;
        let top = view.list.bounds_for_item(index)?.top();
        Some(f32::from(top - view.list.viewport_bounds().top()))
    })
}

fn under_the_header_and_three_rows() -> Option<f32> {
    Some(HEADER_HEIGHT + 3.0 * row_height(12.0))
}

#[gpui::test]
fn a_step_leaves_its_context_rows_in_sight_below_the_held_header(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![two_changes()], cx);

    step(CycleDirection::Next, &view, cx);
    step(CycleDirection::Next, &view, cx);

    let second_change = Item::Row { file: 0, row: 46 };
    assert_eq!(
        below_the_top(second_change, &view, cx),
        under_the_header_and_three_rows()
    );
}

#[gpui::test]
fn a_step_to_an_unread_file_leaves_the_rows_above_its_header_in_sight(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![many_rows(), Content::Unread, many_rows()], cx);

    step(CycleDirection::Next, &view, cx);
    step(CycleDirection::Next, &view, cx);

    assert_eq!(
        below_the_top(Item::Header { file: 1 }, &view, cx),
        under_the_header_and_three_rows()
    );
}

#[gpui::test]
fn a_step_past_a_tall_card_still_brings_the_change_into_view(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![two_changes()], cx);
    let _folder = list_the_worktree(cx);
    let tall = ReviewComment::new(
        path(0),
        DiffSide::OnDisk,
        ChangeScope::Modified,
        45..=45,
        vec!["kept".to_owned()],
        "Guard it.\n".repeat(300),
    );
    cx.update(|_, cx| {
        assert!(change_comments(&WorktreeId::new(WORKTREE), cx, |it| it.push(tall)));
    });
    cx.run_until_parked();

    step(CycleDirection::Next, &view, cx);
    step(CycleDirection::Next, &view, cx);

    let second_change = Item::Row { file: 0, row: 46 };
    assert_eq!(
        below_the_top(second_change, &view, cx),
        under_the_header_and_three_rows()
    );
}

#[gpui::test]
fn a_step_lands_where_it_was_going_though_a_file_above_is_read_before_it_is_drawn(
    cx: &mut TestAppContext,
) {
    let (view, cx) = tab_of(vec![added_rows(&["a"]), two_changes()], cx);
    step(CycleDirection::Next, &view, cx);
    step(CycleDirection::Next, &view, cx);

    view.update(cx, |view, cx| {
        view.step_change(CycleDirection::Next, cx);
        view.land_file(&path(0), many_rows(), false, cx);
    });
    cx.run_until_parked();

    let second_change = Item::Row { file: 1, row: 46 };
    assert_eq!(
        below_the_top(second_change, &view, cx),
        under_the_header_and_three_rows()
    );
}

#[gpui::test]
fn a_match_found_is_put_a_third_of_the_way_down_the_list(cx: &mut TestAppContext) {
    let mut texts = vec!["line"; 120];
    texts[70] = "marker";
    let (view, cx) = tab_of(vec![added_rows(&texts)], cx);

    cx.simulate_keystrokes("cmd-f");
    cx.simulate_input("marker");
    cx.run_until_parked();

    let height = view.read_with(cx, |view, _| view.list.viewport_bounds().size.height);
    let below = below_the_top(Item::Row { file: 0, row: 70 }, &view, cx).unwrap();
    assert!((below - f32::from(height) / 3.0).abs() < 1.0, "{below}");
}

#[gpui::test]
fn a_comment_gone_to_has_the_line_it_quotes_a_few_rows_below_the_held_header(
    cx: &mut TestAppContext,
) {
    let (view, cx) = tab_of(vec![added_rows(&["line"; 200])], cx);
    let _folder = list_the_worktree(cx);
    let (side, scope) = (DiffSide::OnDisk, ChangeScope::Modified);
    let id = add_comment_on(&path(0), side, scope, 71, "line", cx);

    view.update(cx, |view, cx| view.reveal_comment(id, cx));
    cx.run_until_parked();

    assert_eq!(
        below_the_top(Item::Row { file: 0, row: 70 }, &view, cx),
        under_the_header_and_three_rows()
    );
}

#[gpui::test]
fn a_gap_stands_above_the_first_files_box(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![added_rows(&["a"])], cx);

    let header = below_the_top(Item::Header { file: 0 }, &view, cx);

    assert_eq!(header, Some(10.0));
}
