use super::*;

fn built(lines: &[DiffLine]) -> FileRows {
    FileRows::build(lines, true, false)
}

fn line(kind: LineKind, old: Option<u32>, new: Option<u32>, text: &str) -> DiffLine {
    DiffLine::new(kind, old, new, text)
}

/// Rows from lines led by `-`, `+` or a space, numbered as a patch is.
pub(crate) fn patched_rows(lines: &[&str]) -> FileRows {
    let (mut old, mut new) = (0, 0);
    let lines: Vec<_> = lines
        .iter()
        .map(|line| {
            use LineKind::{Added, Context, Removed};
            let (mark, text) = line.split_at(1);
            let kind = match mark {
                "-" => Removed,
                "+" => Added,
                _ => Context,
            };
            old += u32::from(kind != Added);
            new += u32::from(kind != Removed);
            DiffLine::new(
                kind,
                (kind != Added).then_some(old),
                (kind != Removed).then_some(new),
                text,
            )
        })
        .collect();
    FileRows::build(&lines, false, false)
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
fn a_tab_is_drawn_as_spaces_to_the_next_stop_and_ranges_move_with_it() {
    let cut = CutLine::new("\tlet\tx");

    assert_eq!(cut.drawn_text(), "    let x");
    assert_eq!(cut.drawn_range(&(1..4)), 4..7);
    assert_eq!(cut.drawn_offset(5), 8);
}

#[test]
fn a_tab_in_mid_line_reaches_the_next_stop_so_what_follows_lines_up() {
    let rows = patched_rows(&[" a\t= 1", " abc\t= 2", " abcd\t= 3", " é\t= 4"]);

    assert_eq!(
        texts(&rows.unified),
        ["a   = 1", "abc = 2", "abcd    = 3", "é   = 4"]
    );
}

#[test]
fn a_break_inside_a_line_is_drawn_as_its_picture_and_copied_as_it_was() {
    let line = "a\rb\u{b}\u{c}\u{85}c\u{2028}\u{2029}d";
    let rows = patched_rows(&[&format!(" {line}")]);
    let row = &rows.unified[0];

    assert_eq!(row.text.as_ref(), "a␍b␋␌␤c⏎¶d");
    assert_eq!(row.source_text(0..row.text.len()), line);
    let b = row.text.find('b').unwrap();
    assert_eq!(row.source_text(b..b + 1), "b");
    assert_eq!(
        row.drawn_offset(line.find('d').unwrap()),
        row.text.len() - 1
    );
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
    assert_eq!(kept.unified[0].source.as_deref(), Some(long.as_str()));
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

#[test]
fn a_drawn_stretch_reads_back_with_its_tabs_and_a_place_among_a_tabs_spaces_takes_the_nearer_side()
{
    let rows = built(&[line(LineKind::Context, Some(1), Some(1), "\tlets\tx")]);
    let row = &rows.unified[0];

    assert_eq!(row.source_text(0..row.text.len()), "\tlets\tx");
    assert_eq!(row.source_text(4..8), "lets");
    assert_eq!(row.source_text(1..9), "\tlets");
    assert_eq!(row.source_text(3..11), "lets\t");
}

#[test]
fn a_stretch_reaching_a_cut_lines_mark_reads_the_whole_rest_of_the_line() {
    let long = format!("{}tail", "x".repeat(LINE_CHARACTER_LIMIT));
    let rows = built(&[line(LineKind::Context, Some(1), Some(1), &long)]);
    let row = &rows.unified[0];
    let mark_start = row.text.len() - CUT_MARK.len();

    assert_eq!(row.source_text(mark_start - 2..row.text.len()), "xxtail");
    assert_eq!(row.source_text(mark_start - 2..mark_start), "xx");
}

#[test]
fn a_row_drawn_as_the_file_holds_it_keeps_no_second_copy() {
    let rows = built(&[line(LineKind::Context, Some(1), Some(1), "plain")]);

    assert_eq!(rows.unified[0].source, None);
    assert_eq!(rows.unified[0].source_text(1..4), "lai");
}

#[test]
fn the_text_kept_counts_once_with_a_tabbed_lines_own_text_beside_the_drawn_one() {
    let rows = patched_rows(&[" same", "-old", "+new"]);
    assert!(rows.split.is_some());
    assert_eq!(rows.text_memory(), 10);

    let tabbed = patched_rows(&[" \ta"]);
    let drawn = tabbed.unified[0].text.len() as u64;
    assert_eq!(tabbed.text_memory(), drawn + 2);
}
