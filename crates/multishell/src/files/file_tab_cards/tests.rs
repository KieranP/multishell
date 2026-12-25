use gpui::{
    Entity, Modifiers, MouseButton, TestAppContext, UniformListScrollHandle, VisualTestContext,
    point,
};
use multishell_core::model::review_comment::{DiffSide, ReviewCommentId};
use multishell_core::model::settings::FileTabLayout;
use multishell_core::model::tabs::FileTabScroll;
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_core::store::ReviewFile;
use multishell_ui::appearance::Appearance;
use multishell_ui::components::scroll_bar::is_thumb_drawn_for_test;
use multishell_ui::metrics::Metrics;

use super::super::diff::diff_rows::tests::patched_rows;
use super::super::diff::text_selection::SelectedColumn;
use super::super::diff_view::row_height;
use super::super::file_tab::tests::{
    Point, in_gutter, is_tab_focused, list_top, long_tab, read_under_branch, scroll_list,
    show_deleted, show_rows, shown_tab,
};
use super::super::review::CardPlacement;
use super::super::review::test_support::{
    WORKTREE, add_comment_on, click_button, comments, list_the_worktree, texts,
};
use super::super::wheel_axis::tests::swipe;
use super::*;
use crate::review_comments::change_comments;
use crate::workspace_state::change;

const PATH: &str = "a.rs";

/// `view` read whole, its composer open on the first line.
pub(crate) fn open_composer_for_test(view: &Entity<FileTab>, cx: &mut VisualTestContext) {
    view.update_in(cx, |view, window, cx| {
        view.shown = Shown::Text(Arc::new(patched_rows(&[" a"])));
        view.comment_on_rows(SelectedColumn::Unified, 0, 0, window, cx);
    });
    cx.run_until_parked();
}

fn plus_at(view: &Entity<FileTab>, row: usize, cx: &mut VisualTestContext) -> Point {
    in_gutter(view, row, cx) - point(px(row_height(12.0)), px(0.0))
}

fn press_plus(view: &Entity<FileTab>, row: usize, cx: &mut VisualTestContext) {
    let plus = plus_at(view, row, cx);
    cx.simulate_click(plus, Modifiers::none());
    cx.run_until_parked();
}

fn has_composer(view: &Entity<FileTab>, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |view, _| view.composer.is_some())
}

fn cards_after_rows(view: &Entity<FileTab>, cx: &mut VisualTestContext) -> Vec<usize> {
    view.read_with(cx, |view, _| {
        view.cards.laid.iter().map(|it| it.after_row).collect()
    })
}

fn add_comment(
    side: DiffSide,
    scope: ChangeScope,
    line: u32,
    quote: &str,
    cx: &mut VisualTestContext,
) -> ReviewCommentId {
    add_comment_on(PATH, side, scope, line, quote, cx)
}

#[gpui::test]
fn a_press_on_the_plus_writes_a_comment_that_command_return_adds_and_saves(
    cx: &mut TestAppContext,
) {
    let (view, cx) = shown_tab(cx);
    let folder = list_the_worktree(cx);

    press_plus(&view, 1, cx);
    cx.simulate_input("Guard");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("it.");
    cx.simulate_keystrokes("shift-enter");
    assert!(texts(cx).is_empty());
    cx.simulate_keystrokes("secondary-enter");
    cx.run_until_parked();

    let added = comments(cx);
    assert_eq!(texts(cx), ["Guard\nit."]);
    assert_eq!(*added[0].lines(), 2..=2);
    assert_eq!(added[0].quote, ["other"]);
    assert!(!added[0].has_changed_lines());
    assert!(!has_composer(&view, cx) && is_tab_focused(&view, cx));
    assert_eq!(cards_after_rows(&view, cx), [1]);
    let file = ReviewFile::new(&WorktreeId::new(WORKTREE), &folder.path().join("reviews"));
    assert_eq!(file.load().unwrap(), added);
}

#[gpui::test]
fn a_draft_longer_than_its_field_has_a_scroll_bar(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    press_plus(&view, 1, cx);
    assert!(!is_thumb_drawn_for_test("text-field-scroll-bar", cx));

    cx.simulate_keystrokes(&["enter"; 30].join(" "));
    cx.run_until_parked();

    assert!(is_thumb_drawn_for_test("text-field-scroll-bar", cx));
}

#[gpui::test]
fn a_drafts_lines_stand_clear_of_each_other_at_the_largest_font(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    press_plus(&view, 1, cx);
    cx.simulate_keystrokes("enter enter enter");
    let box_height = |cx: &mut VisualTestContext| {
        cx.debug_bounds("review-composer-field")
            .unwrap()
            .size
            .height
    };
    assert_eq!(box_height(cx), px(72.0));
    assert!(!is_thumb_drawn_for_test("text-field-scroll-bar", cx));

    cx.update(|window, cx| {
        cx.global_mut::<Appearance>().metrics = Metrics::new(18.0);
        window.refresh();
    });
    cx.run_until_parked();

    assert_eq!(box_height(cx), px(72.0));
    assert!(is_thumb_drawn_for_test("text-field-scroll-bar", cx));
}

#[gpui::test]
fn undo_takes_back_the_last_word_of_a_draft_and_never_reaches_the_next_composer(
    cx: &mut TestAppContext,
) {
    let (view, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    press_plus(&view, 1, cx);
    cx.simulate_input("Guard it");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("now");
    cx.simulate_keystrokes("secondary-z secondary-z secondary-z secondary-shift-z");
    cx.simulate_keystrokes("secondary-enter");
    assert_eq!(texts(cx), ["Guard it"]);

    press_plus(&view, 0, cx);
    cx.simulate_keystrokes("secondary-z");
    cx.simulate_input("Other");
    cx.simulate_keystrokes("secondary-enter");
    assert_eq!(texts(cx), ["Guard it", "Other"]);
}

#[gpui::test]
fn a_drag_down_the_plus_column_comments_on_every_line_it_crossed(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    let (from, to) = (plus_at(&view, 2, cx), plus_at(&view, 0, cx));

    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.simulate_input("All three");
    cx.simulate_keystrokes("secondary-enter");

    assert_eq!(*comments(cx)[0].lines(), 1..=3);
    assert_eq!(
        comments(cx)[0].quote,
        ["points = 1", "other", "points += 2"]
    );
    assert!(view.read_with(cx, |view, _| view.selection.is_none()));
}

#[gpui::test]
fn the_plus_shows_on_the_row_under_the_pointer_and_goes_as_it_leaves(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    let hovered = |cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| view.gutter.hovered.map(|(_, row)| row))
    };
    let (number, plus) = (in_gutter(&view, 1, cx), plus_at(&view, 2, cx));

    cx.simulate_mouse_move(number, None, Modifiers::none());
    assert_eq!(hovered(cx), Some(1));
    cx.simulate_mouse_move(plus, None, Modifiers::none());
    assert_eq!(hovered(cx), Some(2));
    cx.simulate_mouse_move(number + point(px(300.0), px(0.0)), None, Modifiers::none());
    assert_eq!(hovered(cx), None);
}

#[gpui::test]
fn the_plus_goes_as_a_scroll_moves_its_row_from_under_a_still_pointer(cx: &mut TestAppContext) {
    let (view, cx) = long_tab(&[], cx);
    let _folder = list_the_worktree(cx);
    let hovered = |cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| view.gutter.hovered.map(|(_, row)| row))
    };
    let number = in_gutter(&view, 1, cx);
    cx.simulate_mouse_move(number, None, Modifiers::none());

    swipe(number, &[(0.0, 40.0)], cx);
    assert_eq!(hovered(cx), Some(1));
    swipe(number, &[(0.0, -40.0)], cx);
    assert_eq!(hovered(cx), None);
}

#[gpui::test]
fn escape_drops_the_draft_and_hands_the_keyboard_back(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);

    press_plus(&view, 1, cx);
    cx.simulate_input("Never mind");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();

    assert!(!has_composer(&view, cx) && is_tab_focused(&view, cx));
    assert!(texts(cx).is_empty() && cards_after_rows(&view, cx).is_empty());
}

#[gpui::test]
fn a_second_composer_is_refused_over_unsaved_text_and_takes_the_place_of_an_empty_one(
    cx: &mut TestAppContext,
) {
    let (view, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);

    press_plus(&view, 2, cx);
    press_plus(&view, 1, cx);
    assert_eq!(cards_after_rows(&view, cx), [1]);
    cx.simulate_input("Kept");
    press_plus(&view, 0, cx);

    assert_eq!(cards_after_rows(&view, cx), [1]);
    cx.simulate_keystrokes("secondary-enter");
    assert!(
        texts(cx).is_empty(),
        "the press moved the keyboard to the tab"
    );
    click_button("review-composer-commit".to_owned(), cx);
    assert_eq!(texts(cx), ["Kept"]);
}

#[gpui::test]
fn a_draft_is_kept_while_its_tab_is_hidden_and_over_a_change_of_layout(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    view.update(cx, |view, cx| view.set_in_front(true, cx));
    let lines = [" a", "-b", "+B", " c"];
    show_rows(&view, &lines, cx);
    press_plus(&view, 2, cx);
    cx.simulate_input("Kept");

    view.update(cx, |view, cx| view.set_in_front(false, cx));
    view.update(cx, |view, cx| view.set_in_front(true, cx));
    show_rows(&view, &lines, cx);
    assert_eq!(cards_after_rows(&view, cx), [2]);
    cx.update(|_, cx| {
        change(cx, |store| store.set_file_tab_layout(FileTabLayout::Split));
    });
    cx.run_until_parked();

    assert_eq!(cards_after_rows(&view, cx), [1]);
    assert_eq!(view.read_with(cx, |view, _| view.cards.laid[0].column), 1);
    click_button("review-composer-commit".to_owned(), cx);
    assert_eq!(texts(cx), ["Kept"]);
}

#[gpui::test]
fn edit_turns_a_card_into_the_composer_and_save_rewrites_its_comment(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    let id = add_comment(DiffSide::OnDisk, ChangeScope::Modified, 2, "other", cx);

    click_button(format!("review-edit-{id}"), cx);
    let holds_unsaved =
        |cx: &mut VisualTestContext| view.read_with(cx, |view, cx| view.holds_unsaved_text(cx));
    assert_eq!(cards_after_rows(&view, cx), [1]);
    assert!(!holds_unsaved(cx));
    cx.simulate_input(" Twice.");
    assert!(holds_unsaved(cx));
    cx.simulate_keystrokes("secondary-enter");
    cx.run_until_parked();

    assert_eq!(texts(cx), ["Guard it. Twice."]);
    assert_eq!(comments(cx)[0].id, id);
}

#[gpui::test]
fn a_blank_draft_adds_nothing_and_stays_open_and_an_edit_left_as_it_was_gives_way(
    cx: &mut TestAppContext,
) {
    let (view, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    press_plus(&view, 2, cx);
    cx.simulate_input("  ");
    cx.simulate_keystrokes("secondary-enter");
    assert!(texts(cx).is_empty() && has_composer(&view, cx));
    cx.simulate_keystrokes("escape");

    let id = add_comment(DiffSide::OnDisk, ChangeScope::Modified, 2, "other", cx);
    click_button(format!("review-edit-{id}"), cx);
    press_plus(&view, 0, cx);

    assert_eq!(cards_after_rows(&view, cx), [0, 1]);
}

#[gpui::test]
fn an_edit_whose_comment_went_meanwhile_is_saved_as_a_new_one(cx: &mut TestAppContext) {
    let (_view, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    let id = add_comment(DiffSide::OnDisk, ChangeScope::Modified, 2, "other", cx);
    click_button(format!("review-edit-{id}"), cx);

    cx.update(|_, cx| change_comments(&WorktreeId::new(WORKTREE), cx, Vec::clear));
    cx.simulate_keystrokes("secondary-enter");

    assert_eq!(texts(cx), ["Guard it."]);
    assert_ne!(comments(cx)[0].id, id);
}

#[gpui::test]
fn a_cards_remove_button_takes_its_comment_and_closes_the_gap(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    let id = add_comment(DiffSide::OnDisk, ChangeScope::Modified, 2, "other", cx);
    assert!(view.read_with(cx, |view, _| view.cards.gaps.slot_count()) > 0);

    click_button(format!("review-remove-{id}"), cx);

    assert!(texts(cx).is_empty());
    assert_eq!(
        view.read_with(cx, |view, _| view.cards.gaps.slot_count()),
        0
    );
}

#[gpui::test]
fn comments_and_the_composer_follow_their_lines_over_a_re_read(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    show_rows(&view, &[" a", " b", " c"], cx);
    add_comment(DiffSide::OnDisk, ChangeScope::Modified, 1, "a", cx);
    press_plus_below_cards(&view, 2, cx);
    cx.simulate_input("On c");

    show_rows(&view, &["+new", " a", " b", " c"], cx);
    assert_eq!(cards_after_rows(&view, cx), [1, 3]);
    assert!(!comments(cx)[0].has_changed_lines());

    show_rows(&view, &["+new", " b", "+C"], cx);
    assert!(comments(cx)[0].has_changed_lines());
    assert_eq!(*comments(cx)[0].lines(), 2..=2);
    click_button("review-composer-commit".to_owned(), cx);
    assert!(comments(cx)[1].has_changed_lines());
    assert_eq!(comments(cx)[1].quote, ["c"]);

    show_rows(&view, &[" b", " c", " a"], cx);
    let lines: Vec<_> = comments(cx).iter().map(|it| it.lines().clone()).collect();
    assert_eq!(lines, [3..=3, 2..=2]);
}

fn press_plus_below_cards(view: &Entity<FileTab>, row: usize, cx: &mut VisualTestContext) {
    let slot = view.read_with(cx, |view, _| view.cards.gaps.slot_of(row));
    press_plus(view, slot, cx);
}

#[gpui::test]
fn a_removed_lines_comment_shows_only_under_the_scope_it_was_written_in(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    show_rows(&view, &[" a", "-b", "+B"], cx);
    add_comment(DiffSide::Committed, ChangeScope::Modified, 2, "b", cx);
    add_comment(DiffSide::OnDisk, ChangeScope::Modified, 2, "B", cx);
    assert_eq!(cards_after_rows(&view, cx), [1, 2]);

    read_under_branch(&view, cx);
    show_rows(&view, &[" a", "-x", "+B"], cx);

    assert_eq!(cards_after_rows(&view, cx), [2]);
    assert!(!comments(cx)[0].has_changed_lines());
}

#[gpui::test]
fn a_composer_its_scope_hides_hands_the_keyboard_to_the_tab_and_keeps_its_text(
    cx: &mut TestAppContext,
) {
    let (view, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    show_rows(&view, &[" a", "-b", "+B"], cx);
    press_plus(&view, 1, cx);
    cx.simulate_input("Kept");
    assert!(!is_tab_focused(&view, cx));

    read_under_branch(&view, cx);

    assert!(cards_after_rows(&view, cx).is_empty());
    assert!(is_tab_focused(&view, cx));
    assert!(view.read_with(cx, |view, cx| view.holds_unsaved_text(cx)));
}

#[gpui::test]
fn a_re_read_that_moves_the_rows_ends_a_drag_down_the_gutter(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    let plus = plus_at(&view, 1, cx);

    cx.simulate_mouse_down(plus, MouseButton::Left, Modifiers::none());
    show_rows(&view, &["+new", " points = 1", " other"], cx);
    cx.simulate_mouse_up(plus, MouseButton::Left, Modifiers::none());

    assert!(!has_composer(&view, cx));
}

#[gpui::test]
fn a_gone_files_comments_keep_the_lines_they_were_written_on(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    add_comment(DiffSide::OnDisk, ChangeScope::Modified, 2, "other", cx);

    show_deleted(&view, &["-points = 1", "-x"], cx);

    assert_eq!(*comments(cx)[0].lines(), 2..=2);
    assert!(!comments(cx)[0].has_changed_lines());
}

#[gpui::test]
fn cards_are_placed_once_a_first_draw_has_given_the_list_its_width(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    view.update(cx, |view, _| view.list = UniformListScrollHandle::new());

    add_comment(DiffSide::OnDisk, ChangeScope::Modified, 2, "other", cx);

    assert_eq!(cards_after_rows(&view, cx), [1]);
}

#[gpui::test]
fn a_comment_added_above_the_view_moves_nothing_in_it(cx: &mut TestAppContext) {
    let (view, cx) = long_tab(&[], cx);
    let _folder = list_the_worktree(cx);
    let row = row_height(12.0);
    scroll_list(&view, -50.0 * row, cx);

    add_comment(DiffSide::OnDisk, ChangeScope::Modified, 3, "kept", cx);

    let (slots, in_view) = view.read_with(cx, |view, cx| {
        (view.cards.gaps.slot_count(), view.rows_in_view(cx))
    });
    assert!(slots > 0);
    assert_eq!(list_top(&view, cx), -((50 + slots) as f32) * row);
    assert_eq!(in_view.start, 50);
}

#[gpui::test]
fn a_composer_opened_on_the_last_row_in_view_is_scrolled_into_it(cx: &mut TestAppContext) {
    let (view, cx) = long_tab(&[], cx);
    let _folder = list_the_worktree(cx);
    let (row, view_bounds) = view.read_with(cx, |view, cx| {
        let bounds = view.list.0.borrow().base_handle.bounds();
        (view.rows_in_view(cx).end - 3, bounds)
    });

    press_plus(&view, row, cx);

    let composer = cx.debug_bounds("review-composer").unwrap();
    assert!(composer.bottom() <= view_bounds.bottom());
    assert!(list_top(&view, cx) < 0.0);
}

#[gpui::test]
fn a_plus_refused_over_unsaved_text_scrolls_to_the_composer_holding_it(cx: &mut TestAppContext) {
    let (view, cx) = long_tab(&[], cx);
    let _folder = list_the_worktree(cx);
    press_plus(&view, 1, cx);
    cx.simulate_input("Kept");
    scroll_list(&view, -50.0 * row_height(12.0), cx);
    let view_bounds = view.read_with(cx, |view, _| view.list.0.borrow().base_handle.bounds());
    let in_view = view_bounds.origin + point(px(4.0), px(60.0));

    cx.simulate_click(in_view, Modifiers::none());
    cx.run_until_parked();

    assert_eq!(cards_after_rows(&view, cx), [1]);
    let composer = cx.debug_bounds("review-composer").unwrap();
    assert!(composer.top() >= view_bounds.top() && composer.bottom() <= view_bounds.bottom());
}

#[gpui::test]
fn a_click_under_a_card_chooses_the_row_drawn_there(cx: &mut TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    add_comment(DiffSide::OnDisk, ChangeScope::Modified, 1, "points = 1", cx);
    let slot = view.read_with(cx, |view, _| view.cards.gaps.slot_of(1));
    assert!(slot > 1);

    let on_other = in_gutter(&view, slot, cx);
    cx.simulate_click(on_other, Modifiers::none());

    let row = view.read_with(cx, |view, _| {
        view.selection.as_ref().unwrap().range.start.row
    });
    assert_eq!(row, 1);
}

#[gpui::test]
fn comment_on_lines_is_first_in_the_texts_menu_and_takes_the_selected_rows(
    cx: &mut TestAppContext,
) {
    let (view, cx) = shown_tab(cx);
    let _folder = list_the_worktree(cx);
    let (from, to) = (in_gutter(&view, 0, cx), in_gutter(&view, 1, cx));
    cx.simulate_click(from, Modifiers::none());
    cx.simulate_keystrokes("shift-down shift-end");
    let right = MouseButton::Right;
    cx.simulate_mouse_down(to, right, Modifiers::none());
    cx.simulate_mouse_up(to, right, Modifiers::none());
    cx.run_until_parked();

    click_button("context-menu-item 0".to_owned(), cx);
    cx.simulate_input("Both");
    cx.simulate_keystrokes("secondary-enter");

    assert_eq!(texts(cx), ["Both"]);
    assert_eq!(*comments(cx)[0].lines(), 1..=3);
}

fn measured(after_row: usize, column: usize, height: f32) -> MeasuredCard {
    MeasuredCard {
        placed: PlacedCard {
            column,
            placement: CardPlacement {
                card: CardKey::Composer,
                first_row: after_row,
                after_row,
            },
        },
        height,
    }
}

#[test]
fn a_splits_gap_is_as_tall_as_its_taller_column_and_its_cards_stack() {
    let (laid, gaps) = lay_out(
        &[
            measured(4, 0, 50.0),
            measured(4, 0, 30.0),
            measured(4, 1, 20.0),
        ],
        20.0,
    );

    let tops: Vec<f32> = laid.iter().map(|it| it.top).collect();
    assert_eq!(tops, [7.0, 63.0, 7.0]);
    assert_eq!(gaps, RowGaps::new([(4, 5)]));
}

#[test]
fn a_cards_margins_shrink_by_half_at_most_to_save_a_row() {
    let top_and_rows = |height| {
        let (laid, gaps) = lay_out(&[measured(0, 0, height)], 20.0);
        let rows = (1..5).find(|rows| gaps == RowGaps::new([(0, *rows)]));
        (laid[0].top, rows)
    };
    assert_eq!(top_and_rows(34.0), (3.0, Some(2)));
    assert_eq!(top_and_rows(36.0), (12.0, Some(3)));
}

fn draw_far_below(view: &Entity<FileTab>, cx: &mut VisualTestContext) {
    scroll_list(view, -50.0 * row_height(12.0), cx);
    view.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
}

fn go_to_comment(id: ReviewCommentId, view: &Entity<FileTab>, cx: &mut VisualTestContext) {
    view.update(cx, |view, cx| view.go_to_comment(id, cx));
    cx.run_until_parked();
}

#[gpui::test]
fn going_to_a_comment_scrolls_to_its_card_and_to_its_composer_while_edited(
    cx: &mut TestAppContext,
) {
    let (view, cx) = long_tab(&[], cx);
    let _folder = list_the_worktree(cx);
    let id = add_comment(DiffSide::OnDisk, ChangeScope::Modified, 3, "kept", cx);
    draw_far_below(&view, cx);
    let bounds = view.read_with(cx, |view, _| view.list.0.borrow().base_handle.bounds());
    let is_in_view = |selector: String, cx: &mut VisualTestContext| {
        let card = cx.debug_bounds(Box::leak(selector.into_boxed_str()));
        card.is_some_and(|it| it.top() >= bounds.top() && it.bottom() <= bounds.bottom())
    };
    let card = format!("review-card-{id}");
    assert!(!is_in_view(card.clone(), cx));

    go_to_comment(id, &view, cx);
    assert!(is_in_view(card, cx));

    click_button(format!("review-edit-{id}"), cx);
    draw_far_below(&view, cx);
    assert!(!is_in_view("review-composer".to_owned(), cx));
    go_to_comment(id, &view, cx);
    assert!(is_in_view("review-composer".to_owned(), cx));
}

#[gpui::test]
fn going_to_a_comment_leaves_three_rows_above_the_line_it_quotes_from_either_side(
    cx: &mut TestAppContext,
) {
    let (view, cx) = long_tab(&[], cx);
    let _folder = list_the_worktree(cx);
    let id = add_comment(DiffSide::OnDisk, ChangeScope::Modified, 31, "kept", cx);
    let three_rows_above = -27.0 * row_height(12.0);

    go_to_comment(id, &view, cx);
    assert_eq!(list_top(&view, cx), three_rows_above);

    draw_far_below(&view, cx);
    go_to_comment(id, &view, cx);
    assert_eq!(list_top(&view, cx), three_rows_above);
}

#[gpui::test]
fn going_to_a_comment_the_scope_hides_leaves_the_rows_where_they_are(cx: &mut TestAppContext) {
    let (view, cx) = long_tab(&[], cx);
    let _folder = list_the_worktree(cx);
    let (side, scope) = (DiffSide::Committed, ChangeScope::Branch);
    let id = add_comment(side, scope, 60, "kept", cx);
    view.update(cx, |view, _| view.is_read_owed = false);

    go_to_comment(id, &view, cx);

    assert_eq!(list_top(&view, cx), 0.0);
    assert!(view.read_with(cx, |view, _| view.cards.revealed.is_none()));
}

#[gpui::test]
fn rows_landing_for_a_comment_show_its_card_or_where_they_were_left_if_the_scope_hides_it(
    cx: &mut TestAppContext,
) {
    let on_disk = (DiffSide::OnDisk, ChangeScope::Modified);
    let hidden = (DiffSide::Committed, ChangeScope::Branch);
    for ((side, scope), rows_above_the_top) in [(on_disk, 116.0), (hidden, 49.0)] {
        let (view, cx) = long_tab(&[], cx);
        let _folder = list_the_worktree(cx);
        let id = add_comment(side, scope, 120, "kept", cx);
        view.update(cx, |view, _| {
            view.is_read_owed = false;
            view.shown = Shown::Nothing;
            view.place = Some(FileTabScroll {
                line: 50,
                is_committed_line: false,
                rows_from_line: 0.0,
                x: 0.0,
            });
        });

        go_to_comment(id, &view, cx);
        show_rows(&view, &[" kept"; 200], cx);

        let top = -rows_above_the_top * row_height(12.0);
        assert_eq!(list_top(&view, cx), top, "{side:?}");
    }
}

#[gpui::test]
fn the_stepped_changes_box_runs_past_a_card_inside_it_and_not_past_one_below_it(
    cx: &mut TestAppContext,
) {
    let (view, cx) = long_tab(&[2, 3], cx);
    let _folder = list_the_worktree(cx);
    view.update(cx, |view, cx| view.step_change(CycleDirection::Next, cx));

    for (line, is_past_cards) in [(4, false), (3, true)] {
        add_comment(DiffSide::OnDisk, ChangeScope::Modified, line, "new", cx);
        cx.run_until_parked();

        let past_cards = cx.debug_bounds("stepped-box-past-cards");
        assert_eq!(past_cards.is_some(), is_past_cards, "line {line}");
    }
}
