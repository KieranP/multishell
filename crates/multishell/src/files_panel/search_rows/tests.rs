#![allow(
    clippy::single_range_in_vec_init,
    reason = "a line's matches are a list of ranges, one as often as not"
)]

use std::ops::Range;

use super::*;

fn hit(line: usize, text: &str, matches: Vec<Range<usize>>) -> TextSearchHit {
    TextSearchHit {
        line,
        text: text.to_owned(),
        text_offset: 0,
        match_count: matches.len().max(1),
        matches,
        is_cut_at_start: false,
        is_cut_at_end: false,
    }
}

fn texts(runs: &[HitRun]) -> Vec<(&str, bool)> {
    runs.iter()
        .map(|it| (it.text.as_str(), it.is_match))
        .collect()
}

fn id(path: &str, line: usize) -> HitId {
    HitId {
        path: path.to_owned(),
        line,
    }
}

fn results(files: &[(&str, &[usize])]) -> TextSearchResults {
    let files: Vec<TextSearchFileHits> = files
        .iter()
        .map(|(path, lines)| TextSearchFileHits {
            path: (*path).to_owned(),
            hits: lines
                .iter()
                .map(|line| hit(*line, "x", vec![0..1]))
                .collect(),
        })
        .collect();
    TextSearchResults {
        match_count: files.iter().map(TextSearchFileHits::match_count).sum(),
        files,
        is_capped: false,
    }
}

#[test]
fn the_indent_is_dropped() {
    let runs = hit_runs(&hit(1, "\t  let x = 1", vec![7..8]));

    assert_eq!(
        texts(&runs),
        [("let ", false), ("x", true), (" = 1", false)]
    );
}

#[test]
fn the_indent_is_dropped_from_a_line_with_no_match_coloured() {
    let runs = hit_runs(&hit(1, "\t  let x = 1", vec![]));

    assert_eq!(texts(&runs), [("let x = 1", false)]);
}

#[test]
fn a_match_far_into_the_line_has_the_start_cut_before_it() {
    let text = format!("{}marker", "a".repeat(40));

    let runs = hit_runs(&hit(1, &text, vec![40..46]));

    assert_eq!(
        texts(&runs),
        [("…", false), ("aaaaaaaaaa", false), ("marker", true)]
    );
}

#[test]
fn runs_mark_each_match_between_the_text_around_it() {
    let runs = hit_runs(&hit(1, "a foo b foo", vec![2..5, 8..11]));

    assert_eq!(
        texts(&runs),
        [("a ", false), ("foo", true), (" b ", false), ("foo", true)]
    );
}

#[test]
fn runs_of_a_line_cut_at_both_ends_are_wrapped_in_ellipses() {
    let mut cut = hit(
        1,
        &format!("{}marker{}", "a".repeat(40), "b".repeat(1000)),
        vec![40..46],
    );
    cut.is_cut_at_end = true;

    let runs = hit_runs(&cut);

    assert_eq!(runs.first().unwrap().text, "…");
    assert_eq!(runs.last().unwrap().text, "…");
    let lit: Vec<&str> = runs
        .iter()
        .filter(|it| it.is_match)
        .map(|it| it.text.as_str())
        .collect();
    assert_eq!(lit, ["marker"]);
}

#[test]
fn runs_skip_a_match_overlapping_the_one_before() {
    let runs = hit_runs(&hit(1, "aaaa", vec![0..3, 1..4]));

    assert_eq!(texts(&runs), [("aaa", true), ("a", false)]);
}

#[test]
fn a_path_splits_into_its_name_and_folder_at_the_last_slash() {
    assert_eq!(
        split_path("src/views/a.txt"),
        (Some("src/views/".to_owned()), "a.txt".to_owned())
    );
    assert_eq!(
        split_path("src/\u{301}x.txt"),
        (Some("src/".to_owned()), "\u{301}x.txt".to_owned())
    );
    assert_eq!(split_path("a.txt"), (None, "a.txt".to_owned()));
}

#[test]
fn a_collapsed_files_lines_are_left_out_and_the_selected_line_is_lit() {
    let found = results(&[("a", &[1, 2]), ("b", &[1])]);
    let collapsed = HashSet::from(["a".to_owned()]);

    let rows = search_rows(&found, &collapsed, Some(&id("b", 1)));

    assert_eq!(rows.len(), 3);
    assert!(matches!(
        &rows[0],
        SearchRow::File {
            is_collapsed: true,
            match_count: 2,
            ..
        }
    ));
    assert!(matches!(
        &rows[2],
        SearchRow::Hit {
            is_selected: true,
            ..
        }
    ));
}

#[test]
fn the_widest_line_number_is_the_largest_last_line_of_any_file() {
    let found = results(&[("a", &[3, 120]), ("b", &[7])]);

    assert_eq!(widest_line_number(&found.files), 120);
    assert_eq!(widest_line_number(&[]), 0);
}

#[test]
fn the_summary_counts_matches_and_files_and_says_first_where_git_was_stopped() {
    let mut found = results(&[("a", &[1, 2]), ("b", &[1])]);

    assert_eq!(
        search_summary(&found).as_deref(),
        Some("3 matches in 2 files")
    );
    found.is_capped = true;
    assert_eq!(
        search_summary(&found).as_deref(),
        Some("First 3 matches in 2 files")
    );
    assert_eq!(
        search_summary(&results(&[("a", &[1])])).as_deref(),
        Some("1 match in 1 file")
    );
    assert_eq!(search_summary(&TextSearchResults::default()), None);
}

#[test]
fn the_placeholder_prompts_with_no_query_and_waits_only_on_a_new_one() {
    assert_eq!(
        search_placeholder(true, false, false, false),
        Some(SearchPlaceholder::Prompt)
    );
    assert_eq!(search_placeholder(false, true, false, true), None);
    assert_eq!(search_placeholder(false, false, true, true), None);
    assert_eq!(
        search_placeholder(false, false, false, true),
        Some(SearchPlaceholder::Searching)
    );
    assert_eq!(
        search_placeholder(false, false, false, false),
        Some(SearchPlaceholder::NoMatches)
    );
}

fn lines(shown: &[(&str, usize, bool)]) -> Vec<(HitId, bool)> {
    shown
        .iter()
        .map(|(path, line, is_shown)| (id(path, *line), *is_shown))
        .collect()
}

#[test]
fn down_walks_the_lines_skipping_a_collapsed_file() {
    let all = lines(&[("a", 1, false), ("a", 2, false), ("b", 1, true)]);

    let first = stepped_hit(&all, None, true);

    assert_eq!(first, Some(id("b", 1)));
    assert_eq!(stepped_hit(&all, first.as_ref(), true), Some(id("b", 1)));
}

#[test]
fn a_step_from_a_line_whose_file_was_collapsed_takes_the_next_line_shown_either_way() {
    let all = lines(&[("a", 2, true), ("b", 1, false), ("c", 1, true)]);

    assert_eq!(stepped_hit(&all, Some(&id("b", 1)), true), Some(id("c", 1)));
    assert_eq!(
        stepped_hit(&all, Some(&id("b", 1)), false),
        Some(id("a", 2))
    );
}

#[test]
fn up_with_nothing_selected_takes_the_last_line() {
    let all = lines(&[("a", 1, true), ("a", 2, true)]);

    assert_eq!(stepped_hit(&all, None, false), Some(id("a", 2)));
}

#[test]
fn a_collapsed_file_replaces_only_its_lines_and_a_new_selection_replaces_nothing() {
    let shown = [false, true, true, false, true];
    let collapsed = [false, false, true];

    assert_eq!(changed_span(&shown, &collapsed), Some((1..3, 0)));
    assert_eq!(changed_span(&collapsed, &shown), Some((1..1, 2)));
    assert_eq!(changed_span(&shown, &shown), None);
}

#[test]
fn rows_differing_throughout_are_replaced_whole() {
    assert_eq!(changed_span(&[true, true], &[false]), Some((0..2, 1)));
    assert_eq!(changed_span::<bool>(&[], &[false, true]), Some((0..0, 2)));
    assert_eq!(changed_span(&[false, true], &[]), Some((0..2, 0)));
}

#[test]
fn a_lines_first_match_is_its_text_and_its_place_in_the_whole_line() {
    let cut = TextSearchHit {
        text_offset: 100,
        ..hit(7, "let Total = total", vec![4..9, 12..17])
    };
    let empty = hit(9, "x", Vec::new());
    let found = TextSearchResults {
        files: vec![TextSearchFileHits {
            path: "a.rs".to_owned(),
            hits: vec![cut, empty],
        }],
        ..TextSearchResults::default()
    };
    let first = |line| {
        let path = "a.rs".to_owned();
        first_match(&found, &HitId { path, line })
    };

    assert_eq!(
        first(7),
        Some(LineMatch {
            text: "Total".to_owned(),
            column: 104
        })
    );
    assert_eq!(first(9), None);
    assert_eq!(first(8), None);
}
