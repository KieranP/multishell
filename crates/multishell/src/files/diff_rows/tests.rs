use multishell_highlight::Span;

use super::*;

fn built(lines: &[DiffLine]) -> FileRows {
    FileRows::build(
        lines,
        true,
        false,
        &mut |_: &str, _: Option<&[Range<usize>]>| Vec::<Span>::new(),
    )
}

fn line(kind: LineKind, old: Option<u32>, new: Option<u32>, text: &str) -> DiffLine {
    DiffLine::new(kind, old, new, text)
}

fn texts(rows: &[DiffRow]) -> Vec<&str> {
    rows.iter().map(|row| row.text.as_ref()).collect()
}

fn sample() -> Vec<DiffLine> {
    vec![
        line(LineKind::Context, Some(1), Some(1), "keep"),
        line(LineKind::Removed, Some(2), None, "old a"),
        line(LineKind::Removed, Some(3), None, "old b"),
        line(LineKind::Added, None, Some(2), "new a"),
        line(LineKind::Context, Some(4), Some(3), "tail"),
        line(LineKind::Added, None, Some(4), "end"),
    ]
}

#[test]
fn each_run_of_removed_lines_sits_beside_its_added_ones_the_shorter_padded() {
    let rows = built(&sample());
    let split = rows.split.unwrap();

    assert_eq!(
        texts(&split.committed),
        ["keep", "old a", "old b", "tail", ""]
    );
    assert_eq!(texts(&split.on_disk), ["keep", "new a", "", "tail", "end"]);
    let kinds: Vec<RowKind> = split.committed.iter().map(|row| row.kind).collect();
    assert_eq!(
        kinds,
        [
            RowKind::Context,
            RowKind::Removed,
            RowKind::Removed,
            RowKind::Context,
            RowKind::Padding
        ]
    );
}

#[test]
fn the_bar_counts_the_lines_the_rows_add_and_remove() {
    let rows = built(&sample());

    assert_eq!(
        rows.counts,
        LineCounts {
            added: 2,
            removed: 2
        }
    );
    assert!(rows.offers_split());
}

#[test]
fn a_new_file_offers_no_split_as_one_side_would_be_blank() {
    let lines = vec![
        line(LineKind::Added, None, Some(1), "a"),
        line(LineKind::Added, None, Some(2), "b"),
    ];

    assert!(!built(&lines).offers_split());
}

#[test]
fn an_unchanged_file_has_no_split_and_no_counts() {
    let lines = vec![line(LineKind::Context, Some(1), Some(1), "a")];
    let rows = built(&lines);

    assert!(rows.split.is_none());
    assert!(rows.counts.is_empty());
}

#[test]
fn a_tab_is_drawn_as_spaces_and_ranges_move_with_it() {
    let cut = CutLine::new("\tlet\tx");

    assert_eq!(cut.drawn_text(), "    let    x");
    assert_eq!(cut.drawn_range(&(1..4)), 4..7);
    assert_eq!(cut.drawn_offset(5), 11);
}

#[test]
fn a_line_past_the_limit_is_cut_with_a_mark_and_kept_whole_for_the_last_text_on_disk() {
    let long = "x".repeat(LINE_CHARACTER_LIMIT + 5);
    let lines = vec![line(LineKind::Added, None, Some(1), &long)];

    let rows = built(&lines);

    let row = &rows.unified[0];
    assert_eq!(row.text.chars().count(), LINE_CHARACTER_LIMIT + 1);
    assert!(row.text.ends_with(CUT_MARK));
    let kept = rows.last_text_on_disk();
    assert_eq!(kept.unified[0].uncut.as_deref(), Some(long.as_str()));
}

#[test]
fn the_last_text_on_disk_leaves_removed_lines_out_and_numbers_the_rest() {
    let kept = built(&sample()).last_text_on_disk();

    assert_eq!(texts(&kept.unified), ["keep", "new a", "tail", "end"]);
    let numbers: Vec<Option<u32>> = kept.unified.iter().map(|row| row.new_number).collect();
    assert_eq!(numbers, [Some(1), Some(2), Some(3), Some(4)]);
    assert!(kept.unified.iter().all(|row| row.kind == RowKind::Context));
}

#[test]
fn a_changed_word_is_marked_on_both_of_its_lines() {
    let lines = vec![
        line(
            LineKind::Removed,
            Some(1),
            None,
            "let total = price * count;",
        ),
        line(
            LineKind::Added,
            None,
            Some(1),
            "let total = price * amount;",
        ),
    ];

    let rows = built(&lines);

    assert_eq!(rows.unified[0].changed_parts, vec![(20..25)]);
    assert_eq!(rows.unified[1].changed_parts, vec![(20..26)]);
}
