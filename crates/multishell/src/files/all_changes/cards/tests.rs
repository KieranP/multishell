use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point};
use multishell_core::model::review_comment::{DiffSide, ReviewComment, ReviewCommentId};
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_git::ChangesSince;

use super::super::super::diff_view::row_height;
use super::super::super::review::test_support::{
    WORKTREE, add_comment_on, click_button, comments, list_the_worktree, texts,
};
use super::super::super::wheel_axis::tests::swipe;
use super::super::reads::is_read_at_once;
use super::super::tests::{
    WindowPoint, added_rows, drag, held_after_scrolling_to, in_gutter, item_at_top, land, land_by,
    land_rows, patched, path, since_branch, switch_layout, tab_of,
};
use super::*;
use crate::review_comments::{change_comments, select_comment};
use crate::test_support::drawn_elements::bounds_of;

/// Line 1 added over 29 unchanged lines, which fold.
fn long_file() -> Content {
    let unchanged = (2..=30).map(|line| format!(" line {line}"));
    let lines: Vec<String> = std::iter::once("+line 1".to_owned())
        .chain(unchanged)
        .collect();
    patched(&lines)
}

/// The first file's composer open on its only line.
pub(crate) fn open_composer_for_test(view: &Entity<AllChangesTab>, cx: &mut VisualTestContext) {
    land(&[path(0)], view, cx);
    land_rows(0, added_rows(&["a"]), view, cx);
    press_plus(view, 0, 0, cx);
}

fn plus_at(
    view: &Entity<AllChangesTab>,
    file: usize,
    row: usize,
    cx: &mut VisualTestContext,
) -> WindowPoint {
    in_gutter(view, file, row, cx) - point(px(row_height(12.0)), px(0.0))
}

fn press_plus(view: &Entity<AllChangesTab>, file: usize, row: usize, cx: &mut VisualTestContext) {
    let plus = plus_at(view, file, row, cx);
    cx.simulate_click(plus, Modifiers::none());
    cx.run_until_parked();
}

fn add_comment(file: usize, line: u32, quote: &str, cx: &mut VisualTestContext) -> ReviewCommentId {
    let side = DiffSide::OnDisk;
    add_comment_on(&path(file), side, ChangeScope::Modified, line, quote, cx)
}

/// Each cards item's file and the row it is under.
fn cards_items(view: &Entity<AllChangesTab>, cx: &mut VisualTestContext) -> Vec<(usize, usize)> {
    view.read_with(cx, |view, _| {
        let items = view.items.iter();
        items
            .filter_map(|item| match item {
                Item::Cards { file, after_row } => Some((*file, *after_row)),
                _ => None,
            })
            .collect()
    })
}

fn shown(file: usize, view: &Entity<AllChangesTab>, cx: &mut VisualTestContext) -> Vec<usize> {
    view.read_with(cx, |view, _| {
        super::super::item_geometry::shown_rows(&view.items, file)
    })
}

fn has_tab_keyboard(view: &Entity<AllChangesTab>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| view.read(cx).focus_handle.is_focused(window))
}

fn holds_unsaved(view: &Entity<AllChangesTab>, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |view, cx| view.holds_unsaved_text(cx))
}

#[gpui::test]
fn a_press_on_a_files_plus_comments_on_that_files_own_line(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![added_rows(&["a", "b"]), added_rows(&["c", "d"])], cx);
    let _folder = list_the_worktree(cx);

    press_plus(&view, 1, 1, cx);
    cx.simulate_input("Guard it.");
    cx.simulate_keystrokes("secondary-enter");
    cx.run_until_parked();

    let added = comments(cx);
    assert_eq!(texts(cx), ["Guard it."]);
    assert_eq!(
        (added[0].path.clone(), added[0].lines().clone()),
        (path(1), 2..=2)
    );
    assert_eq!(added[0].quote, ["d"]);
    assert_eq!(cards_items(&view, cx), [(1, 1)]);
    assert!(has_tab_keyboard(&view, cx));
}

#[gpui::test]
fn comments_on_one_line_number_of_two_files_each_show_in_their_own(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![added_rows(&["a", "b"]), added_rows(&["c", "d"])], cx);
    let _folder = list_the_worktree(cx);
    let first = add_comment(0, 1, "a", cx);
    add_comment(1, 1, "c", cx);

    assert_eq!(cards_items(&view, cx), [(0, 0), (1, 0)]);
    click_button(format!("review-remove-{first}"), cx);

    assert_eq!(cards_items(&view, cx), [(1, 0)]);
    assert_eq!(comments(cx)[0].path, path(1));
}

#[gpui::test]
fn a_drag_down_the_plus_column_stops_at_the_end_of_its_file(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![added_rows(&["a", "b"]), added_rows(&["c", "d"])], cx);
    let _folder = list_the_worktree(cx);
    let (from, to) = (plus_at(&view, 0, 0, cx), plus_at(&view, 1, 1, cx));

    drag(from, to, cx);
    cx.simulate_input("Both");
    cx.simulate_keystrokes("secondary-enter");

    assert_eq!(comments(cx)[0].path, path(0));
    assert_eq!(*comments(cx)[0].lines(), 1..=2);
    assert!(view.read_with(cx, |view, _| view.selection.is_none()));
}

#[gpui::test]
fn a_drag_over_a_fold_stops_at_the_last_row_shown_before_it(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![long_file(), added_rows(&["c"])], cx);
    let _folder = list_the_worktree(cx);
    let (from, to) = (plus_at(&view, 0, 1, cx), plus_at(&view, 1, 0, cx));

    drag(from, to, cx);
    cx.simulate_input("Shown only");
    cx.simulate_keystrokes("secondary-enter");

    assert_eq!(*comments(cx)[0].lines(), 2..=4);
}

#[gpui::test]
fn the_plus_shows_in_the_file_under_the_pointer_and_not_on_that_row_of_another(
    cx: &mut TestAppContext,
) {
    let (view, cx) = tab_of(vec![added_rows(&["a", "b"]), added_rows(&["c", "d"])], cx);
    let _folder = list_the_worktree(cx);
    let is_marked = |file: usize, cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| {
            let column = RowsColumn::Unified;
            view.gutter_mark(&path(file), column) != Default::default()
        })
    };
    let (number, text) = (in_gutter(&view, 1, 0, cx), point(px(300.0), px(0.0)));

    cx.simulate_mouse_move(number, None, Modifiers::none());
    assert_eq!((is_marked(0, cx), is_marked(1, cx)), (false, true));
    cx.simulate_mouse_move(number + text, None, Modifiers::none());
    assert!(!is_marked(1, cx));
}

#[gpui::test]
fn the_plus_goes_as_a_scroll_moves_its_row_from_under_a_still_pointer(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![added_rows(&["a"; 200])], cx);
    let _folder = list_the_worktree(cx);
    let is_marked = |cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| {
            let column = RowsColumn::Unified;
            view.gutter_mark(&path(0), column) != Default::default()
        })
    };
    let number = in_gutter(&view, 0, 1, cx);
    cx.simulate_mouse_move(number, None, Modifiers::none());

    swipe(number, &[(0.0, 40.0)], cx);
    assert!(is_marked(cx));
    swipe(number, &[(0.0, -40.0)], cx);
    assert!(!is_marked(cx));
}

#[gpui::test]
fn a_comment_holds_its_lines_and_two_either_side_out_of_a_fold(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![long_file()], cx);
    let _folder = list_the_worktree(cx);
    assert_eq!(shown(0, &view, cx), [0, 1, 2, 3]);

    let id = add_comment(0, 20, "line 20", cx);
    assert_eq!(shown(0, &view, cx), [0, 1, 2, 3, 17, 18, 19, 20, 21]);
    assert_eq!(cards_items(&view, cx), [(0, 19)]);

    click_button(format!("review-remove-{id}"), cx);
    assert_eq!(shown(0, &view, cx), [0, 1, 2, 3]);
}

#[gpui::test]
fn opening_one_piece_of_a_fold_a_comment_split_leaves_the_other_folded(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![long_file()], cx);
    let _folder = list_the_worktree(cx);
    let id = add_comment(0, 15, "line 15", cx);

    view.update(cx, |view, cx| view.open_fold(0, &(4..12), cx));
    cx.run_until_parked();
    assert_eq!(shown(0, &view, cx), (0..17).collect::<Vec<_>>());

    click_button(format!("review-remove-{id}"), cx);
    assert_eq!(shown(0, &view, cx), (0..12).collect::<Vec<_>>());
}

#[gpui::test]
fn a_comment_past_the_files_end_shows_under_its_last_line(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![long_file()], cx);
    let _folder = list_the_worktree(cx);

    add_comment(0, 400, "gone", cx);

    assert_eq!(cards_items(&view, cx), [(0, 29)]);
    assert_eq!(shown(0, &view, cx), [0, 1, 2, 3, 27, 28, 29]);
}

#[gpui::test]
fn a_collapsed_files_comment_waits_for_it_to_expand(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![added_rows(&["a"]), added_rows(&["b"])], cx);
    let _folder = list_the_worktree(cx);
    view.update(cx, |view, cx| view.toggle_collapsed(0, cx));

    add_comment(0, 1, "a", cx);
    assert!(cards_items(&view, cx).is_empty());

    view.update(cx, |view, cx| view.toggle_collapsed(0, cx));
    assert_eq!(cards_items(&view, cx), [(0, 0)]);
}

#[gpui::test]
fn an_unread_files_comment_shows_on_its_line_once_the_file_is_read(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![Content::Unread], cx);
    let _folder = list_the_worktree(cx);
    add_comment(0, 1, "a", cx);
    assert!(cards_items(&view, cx).is_empty());

    land_rows(0, added_rows(&["new", "a"]), &view, cx);

    assert_eq!(cards_items(&view, cx), [(0, 1)]);
    assert_eq!(*comments(cx)[0].lines(), 2..=2);
    assert!(!comments(cx)[0].has_changed_lines());
}

#[gpui::test]
fn collapsing_the_drafts_file_frees_the_keyboard_and_a_plus_elsewhere_brings_it_back(
    cx: &mut TestAppContext,
) {
    let (view, cx) = tab_of(vec![added_rows(&["a"]), added_rows(&["b"])], cx);
    let _folder = list_the_worktree(cx);
    press_plus(&view, 0, 0, cx);
    cx.simulate_input("Kept");

    view.update(cx, |view, cx| view.toggle_collapsed(0, cx));
    cx.run_until_parked();
    assert!(has_tab_keyboard(&view, cx) && holds_unsaved(&view, cx));
    press_plus(&view, 1, 0, cx);

    assert_eq!(cards_items(&view, cx), [(0, 0)]);
    click_button("review-composer-commit".to_owned(), cx);
    assert_eq!(texts(cx), ["Kept"]);
    assert_eq!(comments(cx)[0].path, path(0));
}

#[gpui::test]
fn a_draft_whose_file_leaves_the_list_is_kept_and_back_when_the_file_is(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![], cx);
    let _folder = list_the_worktree(cx);
    land(&[path(0), path(1)], &view, cx);
    land_rows(0, added_rows(&["a"]), &view, cx);
    press_plus(&view, 0, 0, cx);
    cx.simulate_input("Kept");

    land(&[path(1)], &view, cx);
    assert!(cards_items(&view, cx).is_empty());
    assert!(has_tab_keyboard(&view, cx) && holds_unsaved(&view, cx));

    land(&[path(0), path(1)], &view, cx);
    land_rows(0, added_rows(&["new", "a"]), &view, cx);
    assert_eq!(cards_items(&view, cx), [(0, 1)]);
    click_button("review-composer-commit".to_owned(), cx);
    assert_eq!(texts(cx), ["Kept"]);
    assert_eq!(*comments(cx)[0].lines(), 2..=2);
}

#[gpui::test]
fn a_plus_on_another_file_keeps_a_draft_whose_file_waits_to_be_read_again(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![added_rows(&["a"]), added_rows(&["b"])], cx);
    let _folder = list_the_worktree(cx);
    press_plus(&view, 0, 0, cx);
    cx.simulate_input("Kept");
    view.update(cx, |view, cx| {
        view.files[0].content = Content::Unread;
        view.rebuild(cx);
    });
    cx.run_until_parked();
    assert!(!has_tab_keyboard(&view, cx));

    press_plus(&view, 1, 0, cx);
    land_rows(0, added_rows(&["a"]), &view, cx);

    assert_eq!(cards_items(&view, cx), [(0, 0)]);
    click_button("review-composer-commit".to_owned(), cx);
    assert_eq!(texts(cx), ["Kept"]);
}

#[gpui::test]
fn a_draft_is_kept_while_its_tab_is_hidden_and_goes_to_its_side_of_a_split(
    cx: &mut TestAppContext,
) {
    let (view, cx) = tab_of(vec![patched(&[" a", "-b", "+B", " c"])], cx);
    let _folder = list_the_worktree(cx);
    view.update(cx, |view, _| view.is_in_front = true);
    press_plus(&view, 0, 2, cx);
    cx.simulate_input("Kept");

    view.update(cx, |view, cx| view.set_in_front(false, cx));
    cx.run_until_parked();
    assert!(cards_items(&view, cx).is_empty() && holds_unsaved(&view, cx));
    land_rows(0, patched(&[" a", "-b", "+B", " c"]), &view, cx);
    switch_layout(true, &view, cx);

    assert_eq!(cards_items(&view, cx), [(0, 1)]);
    assert_eq!(view.read_with(cx, |view, _| view.cards[0][0].column), 1);
    click_button("review-composer-commit".to_owned(), cx);
    assert_eq!(texts(cx), ["Kept"]);
}

#[gpui::test]
fn a_splits_divider_runs_the_whole_height_beside_a_card_on_the_right(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![patched(&["-b", "+B"])], cx);
    let _folder = list_the_worktree(cx);
    switch_layout(true, &view, cx);
    add_comment(0, 1, "B", cx);

    let left = cx.debug_bounds("diff-column 0").unwrap();
    let right = cx.debug_bounds("diff-column 1").unwrap();

    assert!(right.size.height > px(2.0 * row_height(12.0)));
    assert_eq!(left.size.height, right.size.height);
}

#[gpui::test]
fn a_comment_made_on_a_removed_line_hides_under_another_scope(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![], cx);
    let _folder = list_the_worktree(cx);
    let rows = || patched(&[" a", "-b", "+B"]);
    land(&[path(0)], &view, cx);
    land_rows(0, rows(), &view, cx);
    let (side, scope) = (DiffSide::Committed, ChangeScope::Modified);
    add_comment_on(&path(0), side, scope, 2, "b", cx);
    assert_eq!(cards_items(&view, cx), [(0, 1)]);

    land_by(&[path(0)], since_branch("main"), &view, cx);
    view.update(cx, |view, _| {
        view.read_with.as_mut().unwrap().since = ChangesSince::BranchedFrom("main".to_owned());
    });
    land_rows(0, patched(&[" a", "-x", "+B"]), &view, cx);

    assert!(cards_items(&view, cx).is_empty());
    assert!(!comments(cx)[0].has_changed_lines());
}

#[gpui::test]
fn a_gone_files_comments_keep_the_lines_they_were_written_on(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![added_rows(&["a", "b"])], cx);
    let _folder = list_the_worktree(cx);
    add_comment(0, 2, "b", cx);

    view.update(cx, |view, cx| {
        view.land_file(&path(0), patched(&["-x", "-y"]), true, cx);
    });

    assert_eq!(*comments(cx)[0].lines(), 2..=2);
    assert!(!comments(cx)[0].has_changed_lines());
}

#[gpui::test]
fn a_read_that_moves_the_rows_ends_a_drag_down_the_gutter(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![added_rows(&["a", "b"])], cx);
    let _folder = list_the_worktree(cx);
    let plus = plus_at(&view, 0, 1, cx);

    cx.simulate_mouse_down(plus, MouseButton::Left, Modifiers::none());
    land_rows(0, added_rows(&["new", "a", "b"]), &view, cx);
    cx.simulate_mouse_up(plus, MouseButton::Left, Modifiers::none());

    assert!(view.read_with(cx, |view, _| view.composer.is_none()));
}

fn many_lines() -> Content {
    let lines: Vec<String> = (1..=200).map(|line| format!("line {line}")).collect();
    added_rows(&lines)
}

#[gpui::test]
fn the_row_at_the_top_stays_there_as_a_card_above_comes_and_goes(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![many_lines()], cx);
    let _folder = list_the_worktree(cx);
    held_after_scrolling_to(52, &view, cx);
    let top = Item::Row { file: 0, row: 50 };
    assert_eq!(item_at_top(&view, cx), Some(top.clone()));

    let id = add_comment(0, 3, "line 3", cx);
    assert_eq!(item_at_top(&view, cx), Some(top.clone()));
    view.update(cx, |view, cx| view.remove_comment(id, cx));
    cx.run_until_parked();

    assert_eq!(item_at_top(&view, cx), Some(top));
}

#[gpui::test]
fn a_card_removed_from_the_top_leaves_the_row_under_it_there(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![many_lines()], cx);
    let _folder = list_the_worktree(cx);
    let id = add_comment(0, 50, "line 50", cx);
    held_after_scrolling_to(52, &view, cx);
    let cards = Item::Cards {
        file: 0,
        after_row: 49,
    };
    assert_eq!(item_at_top(&view, cx), Some(cards));

    view.update(cx, |view, cx| view.remove_comment(id, cx));
    cx.run_until_parked();

    let under = Item::Row { file: 0, row: 50 };
    assert_eq!(item_at_top(&view, cx), Some(under));
}

#[gpui::test]
fn a_composer_opened_on_the_last_row_in_view_is_scrolled_into_it(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![many_lines()], cx);
    let _folder = list_the_worktree(cx);
    let bounds = view.read_with(cx, |view, _| view.list.viewport_bounds());
    let last_in_view = (0..200).rfind(|row| {
        let y = in_gutter(&view, 0, *row, cx).y;
        y > bounds.top() && y < bounds.bottom() - px(row_height(12.0))
    });

    press_plus(&view, 0, last_in_view.unwrap(), cx);

    let composer = cx.debug_bounds("review-composer").unwrap();
    assert!(composer.bottom() <= bounds.bottom() && composer.top() > bounds.top());
}

#[gpui::test]
fn a_refused_plus_brings_back_a_composer_just_below_a_card_taller_than_the_view(
    cx: &mut TestAppContext,
) {
    let (view, cx) = tab_of(vec![many_lines()], cx);
    let _folder = list_the_worktree(cx);
    held_after_scrolling_to(100, &view, cx);
    press_plus(&view, 0, 105, cx);
    cx.simulate_input("Kept");
    let tall = ReviewComment::new(
        path(0),
        DiffSide::OnDisk,
        ChangeScope::Modified,
        105..=105,
        vec!["line 105".to_owned()],
        "Guard it.\n".repeat(300),
    );
    cx.update(|_, cx| {
        let worktree = WorktreeId::new(WORKTREE);
        assert!(change_comments(&worktree, cx, |it| it.push(tall)));
    });
    held_after_scrolling_to(0, &view, cx);

    press_plus(&view, 0, 1, cx);

    let bounds = view.read_with(cx, |view, _| view.list.viewport_bounds());
    let composer = cx.debug_bounds("review-composer").unwrap();
    assert!(composer.bottom() <= bounds.bottom() && composer.top() > bounds.top());
}

#[gpui::test]
fn a_composer_scrolled_off_the_screen_keeps_the_keyboard(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![many_lines()], cx);
    let _folder = list_the_worktree(cx);
    press_plus(&view, 0, 1, cx);
    cx.simulate_input("Seen");

    held_after_scrolling_to(150, &view, cx);
    cx.simulate_input(" far");
    cx.simulate_keystrokes("secondary-enter");

    assert_eq!(texts(cx), ["Seen far"]);
}

#[gpui::test]
fn a_comment_inside_the_stepped_change_keeps_its_box(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![added_rows(&["a", "b"])], cx);
    let _folder = list_the_worktree(cx);
    view.update(cx, |view, cx| view.step_change(CycleDirection::Next, cx));
    cx.run_until_parked();
    let boxed = Some((0, 0..2));
    assert_eq!(view.read_with(cx, |view, _| view.stepped_box()), boxed);

    add_comment(0, 1, "a", cx);
    add_comment(0, 2, "b", cx);

    assert_eq!(view.read_with(cx, |view, _| view.stepped_box()), boxed);
}

#[gpui::test]
fn comment_on_lines_takes_the_selection_up_to_the_fold_it_crosses(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![long_file(), added_rows(&["c"])], cx);
    let _folder = list_the_worktree(cx);
    let (from, to) = (in_gutter(&view, 0, 2, cx), in_gutter(&view, 1, 0, cx));
    drag(from, to, cx);
    let right = MouseButton::Right;
    cx.simulate_mouse_down(from, right, Modifiers::none());
    cx.simulate_mouse_up(from, right, Modifiers::none());
    cx.run_until_parked();

    click_button("context-menu-item 0".to_owned(), cx);
    cx.simulate_input("These");
    cx.simulate_keystrokes("secondary-enter");

    assert_eq!(comments(cx)[0].path, path(0));
    assert_eq!(*comments(cx)[0].lines(), 3..=4);
}

fn reveal(id: ReviewCommentId, view: &Entity<AllChangesTab>, cx: &mut VisualTestContext) {
    view.update(cx, |view, cx| view.reveal_comment(id, cx));
    cx.run_until_parked();
}

fn is_card_in_view(
    id: ReviewCommentId,
    view: &Entity<AllChangesTab>,
    cx: &mut VisualTestContext,
) -> bool {
    let list = view.read_with(cx, |view, _| view.list.viewport_bounds());
    let card = bounds_of(&format!("review-card-{id}"), cx);
    card.is_some_and(|card| card.top() > list.top() && card.bottom() <= list.bottom())
}

#[gpui::test]
fn a_comment_revealed_in_a_collapsed_file_is_scrolled_to_with_its_file_expanded(
    cx: &mut TestAppContext,
) {
    let (view, cx) = tab_of(vec![many_lines(), many_lines()], cx);
    let _folder = list_the_worktree(cx);
    let id = add_comment(1, 150, "line 150", cx);
    view.update(cx, |view, cx| view.toggle_collapsed(1, cx));
    cx.run_until_parked();

    reveal(id, &view, cx);
    assert!(is_card_in_view(id, &view, cx));

    held_after_scrolling_to(0, &view, cx);
    assert!(!is_card_in_view(id, &view, cx));
}

#[gpui::test]
fn a_comment_revealed_in_an_unread_file_is_scrolled_to_once_the_file_is_read(
    cx: &mut TestAppContext,
) {
    let (view, cx) = tab_of(vec![many_lines(), Content::Unread], cx);
    let _folder = list_the_worktree(cx);
    let id = add_comment(1, 150, "line 150", cx);

    reveal(id, &view, cx);
    assert!(view.read_with(cx, |view, _| view.near.contains(&path(1))));
    assert!(!is_card_in_view(id, &view, cx));
    land_rows(1, many_lines(), &view, cx);

    assert!(is_card_in_view(id, &view, cx));
}

#[gpui::test]
fn the_file_a_comment_is_being_written_on_is_read_though_scrolled_away(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![many_lines(), many_lines(), many_lines()], cx);
    let _folder = list_the_worktree(cx);
    press_plus(&view, 0, 0, cx);
    cx.update(|window, cx| window.blur(cx));
    let last = view.read_with(cx, |view, _| view.items.len() - 1);
    held_after_scrolling_to(last, &view, cx);

    view.read_with(cx, |view, _| {
        let is_read = |file| is_read_at_once(&path(file), &view.near, view.composer.as_ref());
        assert!(!view.near.contains(&path(0)));
        assert_eq!([0, 1, 2].map(is_read), [true, false, true]);
    });
}

#[gpui::test]
fn a_comment_being_edited_is_revealed_as_its_composer(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![many_lines()], cx);
    let _folder = list_the_worktree(cx);
    let id = add_comment(0, 3, "line 3", cx);
    click_button(format!("review-edit-{id}"), cx);
    held_after_scrolling_to(150, &view, cx);

    reveal(id, &view, cx);

    let list = view.read_with(cx, |view, _| view.list.viewport_bounds());
    let composer = cx.debug_bounds("review-composer").unwrap();
    assert!(composer.top() > list.top() && composer.bottom() <= list.bottom());
}

#[gpui::test]
fn a_revealed_comment_the_scope_hides_is_let_go_and_never_scrolled_to_later(
    cx: &mut TestAppContext,
) {
    let (view, cx) = tab_of(vec![many_lines()], cx);
    let _folder = list_the_worktree(cx);
    let (side, scope) = (DiffSide::Committed, ChangeScope::Branch);
    let id = add_comment_on(&path(0), side, scope, 150, "line 150", cx);

    reveal(id, &view, cx);

    assert!(view.read_with(cx, |view, _| view.revealed_card.is_none()));
}

#[gpui::test]
fn a_composer_never_laid_out_is_given_up_after_a_few_frames(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![many_lines()], cx);
    let _folder = list_the_worktree(cx);
    held_after_scrolling_to(150, &view, cx);
    press_plus(&view, 0, 155, cx);

    view.update(cx, |view, cx| {
        view.list.reset(view.items.len());
        view.reveal_card(CardKey::Composer, &path(0));
        for _ in 0..=FRAMES_TO_SETTLE {
            assert!(view.revealed_card.is_some());
            view.show_revealed_card(cx);
        }
        assert!(view.revealed_card.is_none());
    });
}

#[gpui::test]
fn each_files_header_counts_its_comments_to_send(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![added_rows(&["a"]), added_rows(&["b"])], cx);
    let _folder = list_the_worktree(cx);
    add_comment(1, 1, "b", cx);
    add_comment(1, 1, "b", cx);

    let count = cx.debug_bounds("review-count 2").unwrap();
    let second = view.read_with(cx, |view, _| {
        let header = view.header_of(&path(1)).unwrap();
        view.list.bounds_for_item(header).unwrap()
    });
    assert!(second.contains(&count.center()));
    assert!(cx.debug_bounds("review-count 0").is_none());
}

#[gpui::test]
fn outlining_the_selected_card_moves_nothing_in_it_or_under_it(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![added_rows(&["a", "b"])], cx);
    let _folder = list_the_worktree(cx);
    let id = add_comment(0, 1, "a", cx);
    let selectors = [format!("review-card-{id}"), format!("review-edit-{id}")];
    let places = |cx: &mut VisualTestContext| {
        let under = in_gutter(&view, 0, 1, cx);
        (
            selectors.each_ref().map(|it| bounds_of(it, cx).unwrap()),
            under,
        )
    };
    let before = places(cx);

    cx.update(|_, cx| select_comment(&WorktreeId::new(WORKTREE), id, cx));
    cx.run_until_parked();

    assert_eq!(places(cx), before);
}

#[gpui::test]
fn a_changes_row_clicked_while_a_comment_waits_for_its_file_wins_over_it(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![many_lines(), Content::Unread], cx);
    let _folder = list_the_worktree(cx);
    let id = add_comment(1, 150, "line 150", cx);
    reveal(id, &view, cx);

    view.update(cx, |view, cx| view.reveal(&path(0), cx));
    land_rows(1, many_lines(), &view, cx);

    assert_eq!(item_at_top(&view, cx), Some(Item::Header { file: 0 }));
}

#[gpui::test]
fn the_stepped_changes_box_runs_past_a_card_inside_it(cx: &mut TestAppContext) {
    let (view, cx) = tab_of(vec![added_rows(&["a", "b", "c"])], cx);
    let _folder = list_the_worktree(cx);
    add_comment(0, 2, "b", cx);

    view.update(cx, |view, cx| view.step_change(CycleDirection::Next, cx));
    cx.run_until_parked();

    let past_cards = cx.debug_bounds("stepped-box-past-cards").unwrap();
    let above = cx.debug_bounds("stepped-box 1").unwrap();
    let below = cx.debug_bounds("stepped-box 2").unwrap();
    assert_eq!(past_cards.top(), above.bottom());
    assert_eq!(past_cards.bottom(), below.top());
}
