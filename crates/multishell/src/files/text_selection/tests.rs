use multishell_daemon::{DiffLine, LineKind};
use multishell_highlight::Span;

use super::*;
use crate::files::diff_rows::FileRows;

fn built(lines: &[(LineKind, &str)]) -> FileRows {
    let lines: Vec<DiffLine> = lines
        .iter()
        .map(|(kind, text)| DiffLine::new(*kind, None, None, text))
        .collect();
    FileRows::build(
        &lines,
        true,
        false,
        &mut |_: &str, _: Option<&[Range<usize>]>| Vec::<Span>::new(),
    )
}

fn context(texts: &[&str]) -> Vec<DiffRow> {
    let lines: Vec<(LineKind, &str)> = texts
        .iter()
        .map(|text| (LineKind::Context, *text))
        .collect();
    built(&lines).unified
}

fn edit() -> FileRows {
    built(&[
        (LineKind::Context, "fn total() {"),
        (LineKind::Removed, "    price * count"),
        (LineKind::Added, "    price * count + tax"),
        (LineKind::Context, "}"),
    ])
}

fn at(row: usize, offset: usize) -> TextPoint {
    TextPoint { row, offset }
}

fn selected(column: SelectedColumn, range: Range<TextPoint>) -> TextSelection {
    TextSelection::of(column, range)
}

#[test]
fn a_drag_selects_from_where_it_began_to_where_it_is_either_way() {
    let rows = context(&["alpha beta", "gamma"]);
    let press = TextSelection::press(SelectedColumn::Unified, &rows, at(0, 6), 1);

    assert!(press.is_empty());
    assert_eq!(press.extended(&rows, at(1, 3)).range, at(0, 6)..at(1, 3));
    assert_eq!(press.extended(&rows, at(0, 2)).range, at(0, 2)..at(0, 6));
}

#[test]
fn a_double_click_selects_the_word_and_a_drag_from_it_grows_by_words() {
    let rows = context(&["let total_price = 3;", "count + tax"]);
    let press = TextSelection::press(SelectedColumn::Unified, &rows, at(0, 7), 2);

    assert_eq!(press.range, at(0, 4)..at(0, 15));
    assert_eq!(press.extended(&rows, at(1, 9)).range, at(0, 4)..at(1, 11));
    assert_eq!(press.extended(&rows, at(0, 1)).range, at(0, 0)..at(0, 15));
}

#[test]
fn a_double_click_past_a_lines_end_selects_its_last_word() {
    let rows = context(&["end"]);

    let press = TextSelection::press(SelectedColumn::Unified, &rows, at(0, 3), 2);

    assert_eq!(press.range, at(0, 0)..at(0, 3));
}

#[test]
fn a_triple_click_selects_the_line_and_its_break_but_the_last_line_has_none() {
    let rows = context(&["one", "two"]);

    let first = TextSelection::press(SelectedColumn::Unified, &rows, at(0, 1), 3);
    let last = TextSelection::press(SelectedColumn::Unified, &rows, at(1, 1), 3);

    assert_eq!(first.range, at(0, 0)..at(1, 0));
    assert_eq!(last.range, at(1, 0)..at(1, 3));
    assert_eq!(copied_text(&rows, &first), "one\n");
}

#[test]
fn select_all_runs_from_the_first_rows_start_to_the_last_rows_end() {
    let rows = context(&["one", "two"]);

    let all = TextSelection::all(SelectedColumn::Unified, &rows);

    assert_eq!(all.range, at(0, 0)..at(1, 3));
    assert_eq!(copied_text(&rows, &all), "one\ntwo");
}

#[test]
fn unified_copies_a_selection_holding_removed_and_added_rows_as_git_diff_prints_it() {
    let rows = edit().unified;
    let across = selected(SelectedColumn::Unified, at(1, 6)..at(3, 1));

    assert_eq!(
        copied_text(&rows, &across),
        "-    price * count\n+    price * count + tax\n }\n"
    );
}

#[test]
fn unified_copies_removed_rows_alone_as_plain_text_with_no_marks() {
    let rows = edit().unified;
    let removed = selected(SelectedColumn::Unified, at(0, 3)..at(1, 9));

    assert_eq!(copied_text(&rows, &removed), "total() {\n    price");
}

#[test]
fn a_split_side_copies_its_text_leaving_padding_rows_out() {
    let rows = built(&[
        (LineKind::Context, "head"),
        (LineKind::Removed, "gone"),
        (LineKind::Added, "new a"),
        (LineKind::Added, "new b"),
        (LineKind::Context, "tail"),
    ]);
    let Some(split) = rows.split else {
        panic!("rows with changes have a split");
    };
    let committed = selected(SelectedColumn::Committed, at(1, 0)..at(3, 2));

    assert_eq!(split.committed[2].kind, RowKind::Padding);
    assert_eq!(copied_text(&split.committed, &committed), "gone\nta");
}

#[test]
fn a_split_side_stops_its_copy_at_the_last_row_it_reaches_into() {
    let rows = context(&["one", "two"]);
    let line = selected(SelectedColumn::OnDisk, at(0, 0)..at(1, 0));

    assert_eq!(copied_text(&rows, &line), "one");
}

#[test]
fn a_copy_takes_a_tab_back_where_the_row_draws_it_as_spaces() {
    let rows = context(&["\tlet x"]);

    let all = TextSelection::all(SelectedColumn::Unified, &rows);

    assert_eq!(copied_text(&rows, &all), "\tlet x");
}

#[test]
fn a_row_shows_its_selected_stretch_and_whether_the_tint_runs_to_the_edge() {
    let range = at(0, 2)..at(2, 0);

    assert_eq!(
        selected_on_row(&range, 0, 5),
        Some(RowSelection {
            range: 2..5,
            runs_past_end: true
        })
    );
    assert_eq!(
        selected_on_row(&range, 1, 0),
        Some(RowSelection {
            range: 0..0,
            runs_past_end: true
        })
    );
    assert_eq!(selected_on_row(&range, 2, 4), None);
    assert_eq!(selected_on_row(&(at(0, 1)..at(0, 1)), 0, 4), None);
}

#[test]
fn a_reread_carries_the_selection_onto_the_same_rows_where_they_moved() {
    let before = context(&["a", "keep", "this"]);
    let after = context(&["new", "a", "keep", "this"]);
    let selection = selected(SelectedColumn::Unified, at(1, 1)..at(2, 2));

    let carried = selection.carried(&before, &after);

    assert_eq!(carried.map(|it| it.range), Some(at(2, 1)..at(3, 2)));
}

#[test]
fn a_reread_takes_the_copy_of_the_rows_nearest_where_they_were() {
    let before = context(&["x", "dup", "y", "dup", "z"]);
    let after = context(&["dup", "x", "y", "z", "dup"]);
    let selection = selected(SelectedColumn::Unified, at(3, 0)..at(3, 3));

    let carried = selection.carried(&before, &after);

    assert_eq!(carried.map(|it| it.range), Some(at(4, 0)..at(4, 3)));
}

#[test]
fn a_reread_lets_the_selection_go_once_a_selected_row_changed() {
    let before = context(&["a", "keep"]);
    let after = context(&["a", "kept"]);
    let selection = selected(SelectedColumn::Unified, at(0, 0)..at(1, 2));

    assert_eq!(selection.carried(&before, &after), None);
}

#[test]
fn a_carried_line_selection_ending_past_the_last_row_ends_at_that_rows_end() {
    let before = context(&["one", "two", "three"]);
    let after = context(&["zero", "two"]);
    let line = TextSelection::press(SelectedColumn::Unified, &before, at(1, 0), 3);

    let carried = line.carried(&before, &after);

    assert_eq!(carried.map(|it| it.range), Some(at(1, 0)..at(1, 3)));
}

#[test]
fn a_pointer_above_the_rows_lands_at_the_start_and_below_them_at_the_end() {
    let rows = context(&["one", "two"]);
    let nowhere = |_: &str| 99;

    assert_eq!(point_at(&rows, -4.0, 10.0, nowhere), at(0, 0));
    assert_eq!(point_at(&rows, 25.0, 10.0, nowhere), at(1, 3));
    assert_eq!(point_at(&rows, 12.0, 10.0, |_| 1), at(1, 1));
    assert_eq!(point_at(&rows, 12.0, 10.0, nowhere), at(1, 3));
}

#[test]
fn a_pointer_lands_on_the_place_between_glyphs_nearest_it() {
    let glyphs = [(0, 0.0), (1, 7.0), (2, 14.0)];

    assert_eq!(nearest_offset(&glyphs, (3, 21.0), -5.0), 0);
    assert_eq!(nearest_offset(&glyphs, (3, 21.0), 9.0), 1);
    assert_eq!(nearest_offset(&glyphs, (3, 21.0), 12.0), 2);
    assert_eq!(nearest_offset(&glyphs, (3, 21.0), 80.0), 3);
    assert_eq!(nearest_offset(&[], (0, 0.0), 30.0), 0);
}

#[test]
fn a_split_pointer_falls_in_the_column_under_it_and_on_that_columns_text() {
    assert_eq!(column_at(390.0, 800.0, 2), 0);
    assert_eq!(column_at(410.0, 800.0, 2), 1);
    assert_eq!(column_at(900.0, 800.0, 2), 1);
    assert_eq!(column_at(-3.0, 800.0, 2), 0);
    assert_eq!(text_x(450.0, 1, 800.0, 2, 40.0, 5.0), 15.0);
}

#[test]
fn a_column_is_named_by_its_place_and_layout() {
    assert_eq!(SelectedColumn::at(1, false), SelectedColumn::Unified);
    assert_eq!(SelectedColumn::at(0, true), SelectedColumn::Committed);
    assert_eq!(SelectedColumn::at(1, true), SelectedColumn::OnDisk);
    assert_eq!(SelectedColumn::OnDisk.index(), 1);
}

#[test]
fn a_drag_held_above_the_rows_scrolls_up_below_them_down_and_over_them_not_at_all() {
    assert_eq!(autoscroll_rows(40.0, 50.0, 400.0), -1);
    assert_eq!(autoscroll_rows(410.0, 50.0, 400.0), 1);
    assert_eq!(autoscroll_rows(200.0, 50.0, 400.0), 0);
}

#[test]
fn a_caret_moves_the_end_a_drag_reached_and_holds_the_other() {
    let rows = context(&["alpha beta", "gamma"]);
    let press = TextSelection::press(SelectedColumn::Unified, &rows, at(0, 6), 1);
    let down = press.extended(&rows, at(1, 3));
    assert_eq!(down.caret(), at(1, 3));
    assert_eq!(down.with_caret(at(0, 2)).range, at(0, 2)..at(0, 6));

    let back = press.extended(&rows, at(0, 2));
    assert_eq!(back.caret(), at(0, 2));
    let passed = back.with_caret(at(1, 1));
    assert_eq!(
        (passed.range.clone(), passed.caret()),
        (at(0, 6)..at(1, 1), at(1, 1))
    );
}

#[test]
fn a_right_click_takes_the_word_there_unless_it_falls_in_the_selection() {
    let rows = context(&["alpha beta"]);
    let held = selected(SelectedColumn::Unified, at(0, 3)..at(0, 8));
    let menu_at =
        |column, offset| TextSelection::for_menu(Some(&held), column, &rows, at(0, offset)).range;
    assert_eq!(menu_at(SelectedColumn::Unified, 4), at(0, 3)..at(0, 8));
    assert_eq!(menu_at(SelectedColumn::Unified, 9), at(0, 6)..at(0, 10));
    assert_eq!(menu_at(SelectedColumn::OnDisk, 4), at(0, 0)..at(0, 5));
}

#[test]
fn only_text_on_one_row_is_found_and_its_trailing_blanks_are_not() {
    let rows = context(&["alpha beta  ", "   ", "gamma"]);
    let found = |range| text_to_find(&rows, &selected(SelectedColumn::Unified, range));
    assert_eq!(found(at(0, 6)..at(0, 12)).as_deref(), Some("beta"));
    assert_eq!(found(at(2, 0)..at(2, 5)).as_deref(), Some("gamma"));
    assert_eq!(found(at(0, 0)..at(1, 0)).as_deref(), Some("alpha beta"));
    assert_eq!(found(at(0, 6)..at(2, 2)), None);
    assert_eq!(found(at(1, 0)..at(1, 3)), None);
    assert_eq!(found(at(0, 2)..at(0, 2)), None);
}
