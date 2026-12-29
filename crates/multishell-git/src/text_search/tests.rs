#![allow(
    clippy::single_range_in_vec_init,
    reason = "a line's matches are a list of ranges, one as often as not"
)]

use std::path::Path;
use std::time::Duration;

use multishell_subprocess::process_group::is_pid_in_use;
use multishell_test_support::scratch::shell_wait_for;

use super::output_parser::{OutputParser, line_text};
use super::*;
use crate::test_repository::{
    git_for_tests, git_in, logged_calls, logging_git, repository, scripted_git, write_file,
};

const ON: &str = "\u{1b}[7m";
const OFF: &str = "\u{1b}[m";

fn record(path: &str, line: usize, text: &str) -> Vec<u8> {
    format!("{path}\0{line}\0{text}\n").into_bytes()
}

fn hit(line: usize, matches: usize) -> TextSearchHit {
    TextSearchHit::new(line, "x".to_owned(), (0..matches).map(|_| 0..1).collect())
}

fn utf16_ranges(text: &str, matches: &[std::ops::Range<usize>]) -> Vec<std::ops::Range<usize>> {
    let units = |byte: usize| text[..byte].encode_utf16().count();
    matches
        .iter()
        .map(|it| units(it.start)..units(it.end))
        .collect()
}

#[test]
fn each_coloured_run_is_a_match_in_the_uncoloured_text() {
    let (text, matches) = line_text(format!("{ON}foo{OFF} bar {ON}foo{OFF}").as_bytes());

    assert_eq!(text, "foo bar foo");
    assert_eq!(matches, [0..3, 8..11]);
}

#[test]
fn a_match_past_a_wide_character_is_three_utf16_units_in() {
    let (text, matches) = line_text(format!("😀 {ON}x{OFF}").as_bytes());

    assert_eq!(utf16_ranges(&text, &matches), [3..4]);
}

#[test]
fn a_carriage_return_ending_the_line_is_dropped() {
    let (text, matches) = line_text(format!("a {ON}b{OFF}\r").as_bytes());

    assert_eq!(text, "a b");
    assert_eq!(matches, [2..3]);
}

#[test]
fn a_byte_order_mark_on_line_one_is_dropped_and_the_match_moves_with_it() {
    let mut parser = OutputParser::new(false);

    let hits = parser.feed(&record("a.txt", 1, &format!("\u{feff}say {ON}hi{OFF}")));

    assert_eq!(hits[0].1.text, "say hi");
    assert_eq!(hits[0].1.matches, [4..6]);
}

#[test]
fn a_whole_word_match_inside_a_word_of_non_ascii_letters_is_dropped_with_its_line() {
    let mut parser = OutputParser::new(true);
    let mut output = record("a.txt", 1, &format!("{ON}caf{OFF}é"));
    output.extend(record("a.txt", 2, &format!("n{ON}ä{OFF}ive")));
    output.extend(record("a.txt", 3, &format!("{ON}caf{OFF} au lait")));

    let lines: Vec<usize> = parser.feed(&output).iter().map(|it| it.1.line).collect();

    assert_eq!(lines, [3]);
}

#[test]
fn a_whole_word_line_keeps_its_matches_outside_words() {
    let mut parser = OutputParser::new(true);
    let line = format!("{ON}caf{OFF}é, {ON}caf{OFF}_x, {ON}caf{OFF}.");

    let hits = parser.feed(&record("a.txt", 1, &line));

    assert_eq!(utf16_ranges(&hits[0].1.text, &hits[0].1.matches), [13..16]);
}

#[test]
fn a_whole_word_match_beside_a_number_that_is_no_decimal_digit_is_kept() {
    let mut parser = OutputParser::new(true);
    let mut output = record("a.txt", 1, &format!("5 {ON}cm{OFF}²"));
    output.extend(record("a.txt", 2, &format!("1½{ON}cm{OFF}")));
    output.extend(record("a.txt", 3, &format!("{ON}cm{OFF}2")));
    output.extend(record("a.txt", 4, &format!("{ON}cm{OFF}٣")));

    let lines: Vec<usize> = parser.feed(&output).iter().map(|it| it.1.line).collect();

    assert_eq!(lines, [1, 2]);
}

#[test]
fn a_match_inside_a_word_is_kept_without_whole_word() {
    let mut parser = OutputParser::new(false);

    let hits = parser.feed(&record("a.txt", 1, &format!("{ON}caf{OFF}é")));

    assert_eq!(hits[0].1.matches, [0..3]);
}

#[test]
fn a_record_split_across_chunks_parses_whole() {
    let mut parser = OutputParser::new(false);
    let output = record("dir/a b.txt", 12, &format!("say {ON}hello{OFF}"));

    let hits: Vec<_> = output
        .iter()
        .flat_map(|byte| parser.feed(&[*byte]))
        .collect();

    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].0, "dir/a b.txt");
    assert_eq!((hits[0].1.line, hits[0].1.text.as_str()), (12, "say hello"));
    assert_eq!(hits[0].1.matches, [4..9]);
}

#[test]
fn a_name_holding_a_newline_is_one_name() {
    let mut parser = OutputParser::new(false);

    let hits = parser.feed(&record("odd\nname.txt", 1, "x"));

    assert_eq!(hits[0].0, "odd\nname.txt");
}

#[test]
fn a_record_cut_off_by_a_stop_is_left_out() {
    let mut parser = OutputParser::new(false);
    let mut output = record("a.txt", 1, "x");
    output.extend(b"b.txt\x002\0cut");

    let paths: Vec<String> = parser.feed(&output).into_iter().map(|it| it.0).collect();

    assert_eq!(paths, ["a.txt"]);
}

#[test]
fn a_long_line_is_cut_around_its_first_match_keeping_its_count() {
    let text = format!("{}marker{}marker", "a".repeat(5000), "b".repeat(5000));
    let matches = vec![5000..5006, 10006..10012];

    let hit = TextSearchHit::new(1, text, matches);

    assert_eq!(hit.text.encode_utf16().count(), 1000);
    assert_eq!(hit.matches, [100..106]);
    assert_eq!(hit.match_count, 2);
    assert!(hit.is_cut_at_start && hit.is_cut_at_end);
    assert_eq!(hit.text_offset, 4900);
}

#[test]
fn a_line_git_lists_with_no_coloured_match_counts_as_one_match() {
    assert_eq!(TextSearchHit::new(1, "x".to_owned(), vec![]).match_count, 1);
}

#[test]
fn a_match_running_past_the_cut_is_clamped_to_it() {
    let hit = TextSearchHit::new(1, "a".repeat(3000), vec![50..2500]);

    assert_eq!(hit.matches, [50..1000]);
}

#[test]
fn a_cut_never_splits_a_character_of_two_utf16_units() {
    let text = format!("{}ab", "😀".repeat(1000));
    let b = text.len() - 1;

    let hit = TextSearchHit::new(1, text, vec![b..b + 1]);

    assert!(hit.text.ends_with("ab"));
    assert_eq!(&hit.text[hit.matches[0].clone()], "b");
}

#[test]
fn a_cut_ending_inside_a_character_of_two_utf16_units_stops_before_it() {
    let text = format!("{}😀{}", "a".repeat(999), "z".repeat(100));

    let hit = TextSearchHit::new(1, text, vec![0..1]);

    assert_eq!(hit.text.encode_utf16().count(), 999);
    assert!(hit.is_cut_at_end);
}

#[test]
fn a_file_git_lists_late_is_put_in_path_order() {
    let mut results = TextSearchResults::default();
    for path in ["b", "d", "a", "c"] {
        results.add(path.to_owned(), hit(1, 1));
    }

    let paths: Vec<&str> = results.files.iter().map(|it| it.path.as_str()).collect();

    assert_eq!(paths, ["a", "b", "c", "d"]);
}

#[test]
fn the_limit_cuts_the_file_reaching_it_and_says_it_is_full() {
    let mut results = TextSearchResults::default();
    for line in 1..=4998 {
        assert!(!results.add("a".to_owned(), hit(line, 1)));
    }
    let mut is_full = false;
    for line in 1..=5 {
        is_full = results.add("b".to_owned(), hit(line, 1));
    }
    results.add("c".to_owned(), hit(1, 1));

    assert!(is_full && results.is_capped);
    assert_eq!(results.match_count, 5000);
    assert_eq!(results.files.len(), 2);
}

#[test]
fn a_first_line_matching_past_the_limit_is_kept() {
    let mut results = TextSearchResults::default();

    assert!(results.add("a.cjs".to_owned(), hit(1, 5001)));
    results.add("b".to_owned(), hit(1, 1));

    assert_eq!(results.files.len(), 1);
    assert!(results.is_capped);
}

#[test]
fn lines_with_no_coloured_match_still_reach_the_limit() {
    let mut results = TextSearchResults::default();
    for line in 1..=5001 {
        results.add("a".to_owned(), hit(line, 0));
    }

    assert_eq!(results.match_count, 5000);
    assert!(results.is_capped);
}

#[test]
fn a_line_is_never_split_at_the_limit() {
    let mut results = TextSearchResults::default();
    for line in 1..=4999 {
        results.add("a".to_owned(), hit(line, 1));
    }

    assert!(results.add("b".to_owned(), hit(1, 3)));

    assert_eq!(results.files.len(), 1);
    assert_eq!(results.match_count, 4999);
}

#[test]
fn a_path_starting_with_a_bang_becomes_an_exclude_and_a_lone_bang_is_dropped() {
    let query = TextSearchQuery {
        paths: " src/  !*.test.js ! ".to_owned(),
        ..TextSearchQuery::default()
    };

    assert_eq!(query.pathspecs(), ["src/", ":(exclude)*.test.js"]);
}

#[test]
fn a_field_missing_from_a_query_takes_its_default() {
    let query: TextSearchQuery =
        serde_json::from_str(r#"{"text":"marker","matchesWholeWord":true}"#).unwrap();

    assert_eq!(query.text, "marker");
    assert!(query.matches_whole_word && !query.matches_case);
}

#[test]
fn an_oddly_written_field_takes_its_default_and_leaves_the_rest_of_the_query() {
    let odd = r#"{"text":"marker","matchesCase":"yes","matchesWholeWord":true,"paths":"src/"}"#;
    let query: TextSearchQuery = serde_json::from_str(odd).unwrap();
    let expected = TextSearchQuery {
        text: "marker".to_owned(),
        matches_whole_word: true,
        paths: "src/".to_owned(),
        ..TextSearchQuery::default()
    };
    assert_eq!(query, expected);

    let odd = r#"{"text":7,"matchesWholeWord":1,"isRegularExpression":true,"paths":["src"]}"#;
    let query: TextSearchQuery = serde_json::from_str(odd).unwrap();
    let expected = TextSearchQuery {
        is_regular_expression: true,
        ..TextSearchQuery::default()
    };
    assert_eq!(query, expected);
}

fn query(text: &str) -> TextSearchQuery {
    TextSearchQuery {
        text: text.to_owned(),
        ..TextSearchQuery::default()
    }
}

async fn found(top: &Path, query: &TextSearchQuery) -> TextSearchResults {
    found_with(&git_for_tests(), top, query).await
}

async fn found_with(git: &Path, top: &Path, query: &TextSearchQuery) -> TextSearchResults {
    let (_keep, mut stop) = oneshot::channel();
    let mut results = TextSearchResults::default();
    let outcome = search_text(git, top, query, &mut stop, |files| results.add_files(files))
        .await
        .unwrap();
    match outcome {
        TextSearchOutcome::Ended(end) => results.is_capped = end.is_capped,
        other => panic!("{other:?}"),
    }
    results
}

fn paths(results: &TextSearchResults) -> Vec<&str> {
    results.files.iter().map(|it| it.path.as_str()).collect()
}

fn lines(results: &TextSearchResults) -> Vec<usize> {
    results
        .files
        .iter()
        .flat_map(|it| it.hits.iter().map(|hit| hit.line))
        .collect()
}

#[tokio::test]
async fn search_finds_tracked_and_untracked_files_but_not_ignored_or_binary_ones() {
    let (_scratch, top) = repository();
    write_file(&top, ".gitignore", b"*.log\n");
    write_file(&top, "a.txt", b"a marker\n");
    git_in(&top, &["add", "."]);
    write_file(&top, "b.txt", b"marker\n");
    write_file(&top, "c.log", b"marker\n");
    write_file(&top, "d.bin", b"marker\0\n");

    let results = found(&top, &query("marker")).await;

    assert_eq!(paths(&results), ["a.txt", "b.txt"]);
    assert_eq!(results.files[0].hits[0].text, "a marker");
    assert_eq!(results.files[0].hits[0].matches, [2..8]);
}

#[tokio::test]
async fn a_file_forced_in_despite_the_ignore_rules_is_searched_once() {
    let (_scratch, top) = repository();
    write_file(&top, ".gitignore", b"built/\n*.log\n");
    write_file(&top, "a.txt", b"marker\n");
    write_file(&top, "built/kept.txt", b"marker\n");
    write_file(&top, "kept.log", b"marker\n");
    git_in(&top, &["add", "-f", "a.txt", "built/kept.txt", "kept.log"]);

    let results = found(&top, &query("marker")).await;

    assert_eq!(paths(&results), ["a.txt", "built/kept.txt", "kept.log"]);
}

#[tokio::test]
async fn a_file_forced_in_outside_the_paths_is_left_out() {
    let (_scratch, top) = repository();
    write_file(&top, ".gitignore", b"*.log\n");
    write_file(&top, "src/a.txt", b"marker\n");
    write_file(&top, "kept.log", b"marker\n");
    git_in(&top, &["add", "-f", "src/a.txt", "kept.log"]);
    let query = TextSearchQuery {
        paths: "src/".to_owned(),
        ..query("marker")
    };

    assert_eq!(paths(&found(&top, &query).await), ["src/a.txt"]);
}

#[tokio::test]
async fn the_toggles_narrow_what_matches() {
    let (_scratch, top) = repository();
    write_file(&top, "a.txt", b"Rate\nrate\nrateLimit\nrate(x)\n");
    let with = |text: &str, case: bool, word: bool, regex: bool| TextSearchQuery {
        text: text.to_owned(),
        matches_case: case,
        matches_whole_word: word,
        is_regular_expression: regex,
        paths: String::new(),
    };

    assert_eq!(
        lines(&found(&top, &with("rate", false, false, false)).await),
        [1, 2, 3, 4]
    );
    assert_eq!(
        lines(&found(&top, &with("Rate", true, false, false)).await),
        [1]
    );
    assert_eq!(
        lines(&found(&top, &with("rate", true, true, false)).await),
        [2, 4]
    );
    assert_eq!(
        lines(&found(&top, &with("rate(x)", false, false, false)).await),
        [4]
    );
    assert_eq!(
        lines(&found(&top, &with(r"rate(L|\()", true, false, true)).await),
        [3, 4]
    );
}

#[tokio::test]
async fn letters_past_ascii_fold_their_case_and_a_dot_matches_one_of_them() {
    let (_scratch, top) = repository();
    write_file(&top, "a.txt", "É\né\ncafé\n".as_bytes());

    assert_eq!(lines(&found(&top, &query("é")).await), [1, 2, 3]);
    let regex = TextSearchQuery {
        is_regular_expression: true,
        matches_case: true,
        ..query("caf.")
    };
    let results = found(&top, &regex).await;
    let hit = &results.files[0].hits[0];
    assert_eq!(&hit.text[hit.matches[0].clone()], "café");
}

#[tokio::test]
async fn a_whole_word_inside_a_longer_word_of_non_ascii_letters_is_not_listed() {
    let (_scratch, top) = repository();
    write_file(&top, "a.txt", "café\ncaf\n".as_bytes());
    let query = TextSearchQuery {
        matches_whole_word: true,
        ..query("caf")
    };

    assert_eq!(lines(&found(&top, &query).await), [2]);
}

#[tokio::test]
async fn text_holding_a_newline_matches_no_line_and_runs_no_git() {
    let (scratch, top) = repository();
    write_file(&top, "a.txt", b"one\ntwo\n");
    let git = logging_git(scratch.path());

    let results = found_with(&git, &top, &query("one\ntwo")).await;

    assert!(results.files.is_empty());
    assert!(logged_calls(scratch.path()).is_empty());
}

#[tokio::test]
async fn a_path_starting_with_a_bang_is_left_out() {
    let (_scratch, top) = repository();
    write_file(&top, "src/a.js", b"marker\n");
    write_file(&top, "src/a.test.js", b"marker\n");
    let query = TextSearchQuery {
        paths: "src/ !*.test.js".to_owned(),
        ..query("marker")
    };

    assert_eq!(paths(&found(&top, &query).await), ["src/a.js"]);
}

#[tokio::test]
async fn nothing_matching_ends_with_no_files_not_a_failure() {
    let (_scratch, top) = repository();
    write_file(&top, "a.txt", b"one\n");

    assert!(found(&top, &query("absent")).await.files.is_empty());
}

#[tokio::test]
async fn an_expression_git_cannot_read_fails_with_gits_message() {
    let (_scratch, top) = repository();
    write_file(&top, "a.txt", b"rate\n");
    let query = TextSearchQuery {
        is_regular_expression: true,
        ..query("rate(")
    };
    let (_keep, mut stop) = oneshot::channel();

    let outcome = search_text(&git_for_tests(), &top, &query, &mut stop, |_| {})
        .await
        .unwrap();

    let TextSearchOutcome::Failed(failure) = outcome else {
        panic!("{outcome:?}")
    };
    assert!(!failure.message.is_empty());
}

#[tokio::test]
async fn git_searches_in_a_utf8_locale_whatever_the_daemon_inherited() {
    let (scratch, top) = repository();
    let git = scripted_git(
        scratch.path(),
        &format!(
            "case \"$*\" in *grep*) echo \"$LC_ALL\" > '{}';; esac\nexec \"$GIT\" \"$@\"",
            scratch.path().join("locale").display()
        ),
    );

    found_with(&git, &top, &query("x")).await;

    let locales = std::fs::read_to_string(scratch.path().join("locale")).unwrap();
    assert_eq!(locales.trim(), SEARCH_LOCALE);
}

#[tokio::test]
async fn git_stopped_at_the_limit_leaves_the_list_capped() {
    let (_scratch, top) = repository();
    write_file(&top, "a.txt", "marker\n".repeat(20_000).as_bytes());

    let results = found(&top, &query("marker")).await;

    assert!(results.is_capped);
    assert_eq!(results.match_count, MATCH_LIMIT);
}

#[tokio::test]
async fn the_forced_in_files_are_listed_while_git_searches_the_rest() {
    let (scratch, top) = repository();
    write_file(&top, "a.txt", "marker\n");
    let listing = scratch.path().join("listing");
    let body = format!(
        "case \"$*\" in\n*ls-files*) touch '{0}';;\n\
         *grep*) {1}\n[ -e '{0}' ] || exit 2;;\nesac\nexec \"$GIT\" \"$@\"",
        listing.display(),
        shell_wait_for(&listing)
    );
    let git = scripted_git(scratch.path(), &body);

    let results = found_with(&git, &top, &query("marker")).await;

    assert_eq!(paths(&results), ["a.txt"]);
}

#[tokio::test]
async fn the_first_files_are_handed_over_while_git_still_searches() {
    let (scratch, top) = repository();
    let seen = scratch.path().join("seen");
    let git = scripted_git(
        scratch.path(),
        &format!(
            r#"case "$*" in *--untracked*) ;; *) exec "$GIT" "$@" ;; esac
printf 'a.txt\0001\000\033[7mx\033[m\n'
{wait_for_seen}
[ -e '{seen}' ] && printf 'b.txt\0002\000\033[7mx\033[m\n'
exit 0"#,
            wait_for_seen = shell_wait_for(&seen),
            seen = seen.display()
        ),
    );
    let (_keep, mut stop) = oneshot::channel();
    let mut handed_over = Vec::new();

    let outcome = search_text(&git, &top, &query("x"), &mut stop, |files| {
        std::fs::write(&seen, "").unwrap();
        handed_over.push(files.into_iter().map(|it| it.path).collect::<Vec<_>>());
    })
    .await
    .unwrap();

    assert_eq!(handed_over, [["a.txt"], ["b.txt"]]);
    assert_eq!(outcome, ENDED_WHOLE);
}

#[test]
fn lines_of_one_file_from_two_pieces_join_under_it_and_count_as_one_file() {
    let file = |path: &str, line| TextSearchFileHits {
        path: path.to_owned(),
        hits: vec![hit(line, 2)],
    };
    let mut results = TextSearchResults::default();

    results.add_files(vec![file("b", 1)]);
    results.add_files(vec![file("b", 2), file("a", 1)]);

    assert_eq!(paths(&results), ["a", "b"]);
    assert_eq!(lines(&results), [1, 1, 2]);
    assert_eq!(results.match_count, 6);
}

#[tokio::test]
async fn a_stop_ends_the_search_as_stopped() {
    let (scratch, top) = repository();
    let git = scripted_git(scratch.path(), "sleep 30");
    let (stopping, mut stop) = oneshot::channel();
    stopping.send(()).unwrap();

    let outcome = search_text(&git, &top, &query("x"), &mut stop, |_| {})
        .await
        .unwrap();

    assert!(matches!(outcome, TextSearchOutcome::Stopped));
}

#[tokio::test]
async fn a_search_that_ends_early_ends_the_listing_of_the_forced_in_files_too() {
    let (scratch, top) = repository();
    let listing = scratch.path().join("listing");
    for grep in ["exec sleep 30", "exit 2"] {
        let body = format!(
            "case \"$*\" in\n*ls-files*) echo $$ > '{0}.part'; mv '{0}.part' '{0}'; \
             exec sleep 30;;\nesac\n{1}\n{grep}",
            listing.display(),
            shell_wait_for(&listing)
        );
        let git = scripted_git(scratch.path(), &body);
        let (stopping, mut stop) = oneshot::channel();
        let query = query("x");

        let mut searching = std::pin::pin!(search_text(&git, &top, &query, &mut stop, |_| {}));
        let is_listing = async {
            while !listing.exists() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        let ended = tokio::select! {
            outcome = &mut searching => Some(outcome),
            () = is_listing => None,
        };
        let _ended_by_itself = stopping.send(());
        let outcome = match ended {
            Some(outcome) => outcome,
            None => searching.await,
        };

        assert_ne!(outcome.unwrap(), ENDED_WHOLE, "{grep}");
        let pid = std::fs::read_to_string(&listing).unwrap();
        let pid = pid.trim().parse().unwrap();
        let gone = async {
            while is_pid_in_use(pid) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        let is_gone = tokio::time::timeout(Duration::from_secs(5), gone).await;
        assert!(is_gone.is_ok(), "{grep}");
        std::fs::remove_file(&listing).unwrap();
    }
}

#[tokio::test]
async fn git_killed_with_nothing_said_fails_with_its_status() {
    let (scratch, top) = repository();
    let git = scripted_git(scratch.path(), "exit 2");
    let (_keep, mut stop) = oneshot::channel();

    let outcome = search_text(&git, &top, &query("x"), &mut stop, |_| {})
        .await
        .unwrap();

    let TextSearchOutcome::Failed(failure) = outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(
        (failure.message.as_str(), failure.exit),
        ("", ProgramExit::Code(2))
    );
}
