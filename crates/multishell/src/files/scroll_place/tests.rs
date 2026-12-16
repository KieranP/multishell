use std::ops::Range;

use multishell_daemon::{DiffLine, LineKind};
use multishell_highlight::Span;

use super::*;

fn line(kind: LineKind, old: Option<u32>, new: Option<u32>, text: &str) -> DiffLine {
    DiffLine::new(kind, old, new, text)
}

/// Unified: keep, old a, old b, new a, tail, end. Split's left: keep, old a,
/// old b, tail, padding; its right: keep, new a, padding, tail, end.
fn edit() -> FileRows {
    let lines = vec![
        line(LineKind::Context, Some(1), Some(1), "keep"),
        line(LineKind::Removed, Some(2), None, "old a"),
        line(LineKind::Removed, Some(3), None, "old b"),
        line(LineKind::Added, None, Some(2), "new a"),
        line(LineKind::Context, Some(4), Some(3), "tail"),
        line(LineKind::Added, None, Some(4), "end"),
    ];
    FileRows::build(
        &lines,
        true,
        false,
        &mut |_: &str, _: Option<&[Range<usize>]>| Vec::<Span>::new(),
    )
}

fn place(line: i64, is_committed_line: bool, rows_from_line: f64) -> FileTabScroll {
    FileTabScroll {
        line,
        is_committed_line,
        rows_from_line,
        x: 0.0,
    }
}

#[test]
fn a_place_is_the_top_rows_line_on_disk_and_how_far_into_it_the_top_is() {
    let rows = edit();

    let held = place_at_row(&rows, false, 4.5, 30.0);

    assert_eq!(
        held,
        FileTabScroll {
            line: 3,
            is_committed_line: false,
            rows_from_line: 0.5,
            x: 30.0
        }
    );
    assert_eq!(row_of_place(&rows, false, &held), 4.5);
}

#[test]
fn a_removed_row_at_the_top_is_held_by_its_committed_line() {
    let rows = edit();

    let held = place_at_row(&rows, false, 2.0, 0.0);

    assert_eq!(held, place(3, true, 0.0));
    assert_eq!(row_of_place(&rows, false, &held), 2.0);
}

#[test]
fn a_switch_from_unified_to_split_keeps_the_same_line_at_the_top() {
    let rows = edit();

    let held = place_at_row(&rows, false, 4.0, 0.0);

    assert_eq!(row_of_place(&rows, true, &held), 3.0);
}

#[test]
fn a_split_showing_a_removed_line_on_its_left_switches_back_to_that_line() {
    let rows = edit();

    let held = place_at_row(&rows, true, 2.0, 0.0);

    assert_eq!(held, place(3, true, 0.0));
    assert_eq!(row_of_place(&rows, false, &held), 2.0);
}

#[test]
fn a_split_with_padding_on_its_left_is_held_by_its_right_sides_line() {
    let rows = edit();

    let held = place_at_row(&rows, true, 4.0, 0.0);

    assert_eq!(held, place(4, false, 0.0));
    assert_eq!(row_of_place(&rows, false, &held), 5.0);
}

#[test]
fn a_place_past_the_file_lands_on_its_last_row() {
    let rows = edit();

    assert_eq!(row_of_place(&rows, false, &place(900, false, 2.0)), 5.0);
    assert_eq!(row_of_place(&rows, false, &place(0, false, 40.0)), 5.0);
    assert_eq!(row_of_place(&rows, false, &place(0, false, 1.5)), 1.5);
}

#[test]
fn a_file_with_no_rows_is_held_at_its_start() {
    let rows = FileRows::build(
        &[],
        true,
        false,
        &mut |_: &str, _: Option<&[Range<usize>]>| Vec::<Span>::new(),
    );

    assert_eq!(place_at_row(&rows, false, 0.0, 0.0), place(0, false, 0.0));
    assert_eq!(row_of_place(&rows, false, &place(12, false, 0.0)), 0.0);
}

#[test]
fn the_list_offset_and_the_top_row_convert_by_the_row_height() {
    assert_eq!(top_row(-34.0, 17.0), 2.0);
    assert_eq!(top_row(0.0, 17.0), 0.0);
    assert_eq!(offset_for_row(2.5, 10.0), -25.0);
}

#[test]
fn the_rows_in_view_hold_those_partly_in_it() {
    assert_eq!(rows_in_view(-25.0, 40.0, 10.0), 2..7);
    assert_eq!(rows_in_view(0.0, 40.0, 10.0), 0..4);
}
