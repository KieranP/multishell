//! The words changed text differs from the text it replaced in, which the
//! view paints darker. See docs/design/files/file-tabs.md.

use std::collections::HashMap;
use std::ops::Range;

use icu_properties::CodePointSetData;
use icu_properties::props::GraphemeExtend;
use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory};

/// Ranges are UTF-8 bytes of each text. `Rewritten` shares under half the
/// shorter text, where marking nearly everything darker would tell nothing.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum WordDiffOutcome {
    Changed {
        old: Vec<Range<usize>>,
        new: Vec<Range<usize>>,
    },
    Rewritten,
    TooLongToCompare,
}

/// The work one comparison may do, in diagonals tried and tokens matched: a
/// few hundred rewritten lines; past it the caller pairs line with line.
const COMPARED_PAIR_LIMIT: usize = 1_000_000;

/// Every run of spaces, a newline among them, is one token: a rewrap moving
/// a break changes no word.
const SPACE_TOKEN_ID: usize = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RunSide {
    Removed,
    Added,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TokenClass {
    Word,
    Space,
    Other,
}

struct Token {
    range: Range<usize>,
    is_space: bool,
}

struct KeptTokens {
    old: Vec<bool>,
    new: Vec<bool>,
}

/// Draws on a budget shared by several comparisons, which all stop once it
/// is spent, so a thousand long lines paired one by one cannot hold up a diff.
pub(crate) fn changed_parts(old: &str, new: &str, budget: &mut usize) -> WordDiffOutcome {
    let old_tokens = tokens(old);
    let new_tokens = tokens(new);
    let mut ids = HashMap::new();
    let old_ids = interned_ids(old, &old_tokens, &mut ids);
    let new_ids = interned_ids(new, &new_tokens, &mut ids);
    let lone_punctuation: Vec<bool> = old_tokens
        .iter()
        .map(|token| is_lone_punctuation(token_text(old, token)))
        .collect();
    let Some(kept) = kept_tokens(&old_ids, &new_ids, &lone_punctuation, budget) else {
        return WordDiffOutcome::TooLongToCompare;
    };
    let shared: usize = old_tokens
        .iter()
        .zip(&kept.old)
        .filter(|(_, is_kept)| **is_kept)
        .map(|(token, _)| non_space_units(token_text(old, token)))
        .sum();
    let shorter = non_space_units(old).min(non_space_units(new));
    if shorter == 0 || shared.saturating_mul(2) < shorter {
        return WordDiffOutcome::Rewritten;
    }
    WordDiffOutcome::Changed {
        old: merged(unkept_ranges(&old_tokens, &kept.old)),
        new: merged(unkept_ranges(&new_tokens, &kept.new)),
    }
}

/// A removed run and the added run after it are diffed as one text, so a
/// rewrap's moved words still match.
pub(super) fn changed_parts_by_line(lines: &[(RunSide, &str)]) -> Vec<Vec<Range<usize>>> {
    let mut marked = vec![Vec::new(); lines.len()];
    let mut index = 0;
    while index < lines.len() {
        let removed_start = index;
        let added_start = run_end(lines, removed_start, RunSide::Removed);
        if added_start == removed_start {
            index += 1;
            continue;
        }
        index = run_end(lines, added_start, RunSide::Added);
        if index == added_start {
            continue;
        }
        let removed = run_texts(lines, removed_start..added_start);
        let added = run_texts(lines, added_start..index);
        let (removed_marks, added_marks) = marked_runs(&removed, &added);
        let run_marks = removed_marks.into_iter().chain(added_marks);
        for (line_marks, marks) in marked.iter_mut().skip(removed_start).zip(run_marks) {
            *line_marks = marks;
        }
    }
    marked
}

fn run_end(lines: &[(RunSide, &str)], start: usize, side: RunSide) -> usize {
    let length = lines
        .get(start..)
        .unwrap_or_default()
        .iter()
        .take_while(|(line_side, _)| *line_side == side)
        .count();
    start + length
}

fn run_texts<'text>(lines: &[(RunSide, &'text str)], run: Range<usize>) -> Vec<&'text str> {
    let run_lines = lines.get(run).unwrap_or_default();
    run_lines.iter().map(|(_, text)| *text).collect()
}

type LineMarks = Vec<Vec<Range<usize>>>;

fn marked_runs(removed: &[&str], added: &[&str]) -> (LineMarks, LineMarks) {
    let mut budget = COMPARED_PAIR_LIMIT;
    match changed_parts(&removed.join("\n"), &added.join("\n"), &mut budget) {
        WordDiffOutcome::Changed { old, new } => {
            (cut_onto_lines(&old, removed), cut_onto_lines(&new, added))
        }
        WordDiffOutcome::Rewritten => (Vec::new(), Vec::new()),
        WordDiffOutcome::TooLongToCompare => marked_line_by_line(removed, added),
    }
}

fn marked_line_by_line(removed: &[&str], added: &[&str]) -> (LineMarks, LineMarks) {
    let mut budget = COMPARED_PAIR_LIMIT;
    let mut removed_marks = vec![Vec::new(); removed.len()];
    let mut added_marks = vec![Vec::new(); added.len()];
    let pairs = removed.iter().zip(added);
    let pair_marks = removed_marks.iter_mut().zip(added_marks.iter_mut());
    for ((old_text, new_text), (old_marks, new_marks)) in pairs.zip(pair_marks) {
        match changed_parts(old_text, new_text, &mut budget) {
            WordDiffOutcome::TooLongToCompare => break,
            WordDiffOutcome::Rewritten => {}
            WordDiffOutcome::Changed { old, new } => {
                *old_marks = kept_if_partial(old, old_text);
                *new_marks = kept_if_partial(new, new_text);
            }
        }
    }
    (removed_marks, added_marks)
}

/// `parts`, in text order, of a run's text joined by `\n`, cut onto its lines.
fn cut_onto_lines(parts: &[Range<usize>], texts: &[&str]) -> LineMarks {
    let mut start = 0;
    let mut next = 0;
    let mut marked = Vec::with_capacity(texts.len());
    for text in texts {
        let line = start..start + text.len();
        let mut local = Vec::new();
        while let Some(part) = parts.get(next)
            && part.start < line.end
        {
            let clipped = part.start.max(line.start)..part.end.min(line.end);
            if clipped.start < clipped.end {
                local.push(clipped.start - start..clipped.end - start);
            }
            if part.end > line.end {
                break;
            }
            next += 1;
        }
        marked.push(kept_if_partial(local, text));
        start = line.end + 1;
    }
    marked
}

/// A line changed whole keeps no parts: its line's tint already says so.
fn kept_if_partial(parts: Vec<Range<usize>>, text: &str) -> Vec<Range<usize>> {
    let marked_units: usize = parts
        .iter()
        .map(|part| text.get(part.clone()).map_or(0, non_space_units))
        .sum();
    if marked_units > 0 && marked_units < non_space_units(text) {
        parts
    } else {
        Vec::new()
    }
}

/// UTF-16 units that are not whitespace by the tokens' test, which a share is
/// counted in: in UTF-8 one Chinese letter would weigh three ASCII ones.
fn non_space_units(text: &str) -> usize {
    text.chars()
        .filter(|character| token_class(*character) != TokenClass::Space)
        .map(char::len_utf16)
        .sum()
}

/// Runs of letters, digits and `_`, runs of spaces, and each other
/// character alone; a combining mark stays with what it marks.
fn tokens(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut start = 0;
    let mut current: Option<TokenClass> = None;
    for (offset, character) in text.char_indices() {
        let class = token_class(character);
        let extends_current = joins_previous(character) && current.is_some();
        if !extends_current && (Some(class) != current || class == TokenClass::Other) {
            if let Some(current_class) = current
                && offset > start
            {
                tokens.push(Token {
                    range: start..offset,
                    is_space: current_class == TokenClass::Space,
                });
            }
            start = offset;
            current = Some(class);
        }
    }
    if let Some(current_class) = current
        && text.len() > start
    {
        tokens.push(Token {
            range: start..text.len(),
            is_space: current_class == TokenClass::Space,
        });
    }
    tokens
}

/// ASCII is answered by value, which spares most of a line the lookup of its
/// characters' properties.
fn token_class(character: char) -> TokenClass {
    match character {
        '0'..='9' | 'A'..='Z' | 'a'..='z' | '_' => TokenClass::Word,
        '\t' | '\n' | '\r' | ' ' => TokenClass::Space,
        _ if character.is_ascii() => TokenClass::Other,
        _ if character.is_alphanumeric() => TokenClass::Word,
        _ if character.is_whitespace() => TokenClass::Space,
        _ => TokenClass::Other,
    }
}

fn joins_previous(character: char) -> bool {
    const ZERO_WIDTH_JOINER: char = '\u{200D}';
    let extends_grapheme = CodePointSetData::new::<GraphemeExtend>().contains(character);
    extends_grapheme || character == ZERO_WIDTH_JOINER
}

fn is_lone_punctuation(token: &str) -> bool {
    let mut characters = token.chars();
    match (characters.next(), characters.next()) {
        (Some(character), None) => {
            character.general_category_group() == GeneralCategoryGroup::Punctuation
        }
        _ => false,
    }
}

fn token_text<'text>(text: &'text str, token: &Token) -> &'text str {
    text.get(token.range.clone()).unwrap_or_default()
}

fn interned_ids<'text>(
    text: &'text str,
    tokens: &[Token],
    ids: &mut HashMap<&'text str, usize>,
) -> Vec<usize> {
    tokens
        .iter()
        .map(|token| {
            if token.is_space {
                return SPACE_TOKEN_ID;
            }
            let next_id = ids.len() + 1;
            *ids.entry(token_text(text, token)).or_insert(next_id)
        })
        .collect()
}

/// The tokens both texts keep, by index: the shared ends, then a longest
/// common subsequence of what lies between; `None` past the budget.
fn kept_tokens(
    old: &[usize],
    new: &[usize],
    lone_punctuation: &[bool],
    budget: &mut usize,
) -> Option<KeptTokens> {
    let prefix = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let old_rest = old.get(prefix..).unwrap_or_default();
    let new_rest = new.get(prefix..).unwrap_or_default();
    let suffix = old_rest
        .iter()
        .rev()
        .zip(new_rest.iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let old_middle = old_rest
        .get(..old_rest.len().saturating_sub(suffix))
        .unwrap_or_default();
    let new_middle = new_rest
        .get(..new_rest.len().saturating_sub(suffix))
        .unwrap_or_default();
    let mut kept = KeptTokens {
        old: ends_kept(old.len(), prefix, suffix),
        new: ends_kept(new.len(), prefix, suffix),
    };
    let common = shortest_edit_matches(old_middle, new_middle, budget)?;
    for (pair, &(old_index, new_index)) in common.iter().enumerate() {
        let before = pair
            .checked_sub(1)
            .and_then(|previous| common.get(previous));
        let after = common.get(pair + 1);
        let is_isolated_old = is_isolated(
            old_index,
            old_middle.len(),
            before.map(|matched| matched.0),
            after.map(|matched| matched.0),
        );
        let is_isolated_new = is_isolated(
            new_index,
            new_middle.len(),
            before.map(|matched| matched.1),
            after.map(|matched| matched.1),
        );
        let is_lone = lone_punctuation
            .get(prefix + old_index)
            .copied()
            .unwrap_or(false);
        if is_lone && (is_isolated_old || is_isolated_new) {
            continue;
        }
        if let Some(is_kept) = kept.old.get_mut(prefix + old_index) {
            *is_kept = true;
        }
        if let Some(is_kept) = kept.new.get_mut(prefix + new_index) {
            *is_kept = true;
        }
    }
    Some(kept)
}

fn ends_kept(count: usize, prefix: usize, suffix: usize) -> Vec<bool> {
    let suffix_start = count.saturating_sub(suffix);
    (0..count)
        .map(|index| index < prefix || index >= suffix_start)
        .collect()
}

/// A lone `.` matched between changed words would split one change in two,
/// so a match touching no other match is dropped when it is punctuation.
fn is_isolated(index: usize, count: usize, before: Option<usize>, after: Option<usize>) -> bool {
    let is_apart_from_before = before.map_or(index > 0, |previous| previous + 1 != index);
    let is_apart_from_after = after.map_or(index + 1 < count, |next| next != index + 1);
    is_apart_from_before && is_apart_from_after
}

/// The tokens matched by a shortest edit script, Myers' O(ND) diff, as index
/// pairs: a few edits in long lines cost little, where a table cost N×M.
fn shortest_edit_matches(
    old: &[usize],
    new: &[usize],
    budget: &mut usize,
) -> Option<Vec<(usize, usize)>> {
    if old.is_empty() || new.is_empty() {
        return Some(Vec::new());
    }
    let most_edits = old.len() + new.len();
    // Diagonal k is stored at slot `offset + k`, so no slot is negative.
    let offset = most_edits + 1;
    let mut furthest = vec![0; 2 * offset + 1];
    let mut trace: Vec<Vec<usize>> = Vec::new();
    for edits in 0..=most_edits {
        let window = furthest.get(offset - edits - 1..=offset + edits + 1);
        trace.push(window.unwrap_or_default().to_vec());
        for slot in (offset - edits..=offset + edits).step_by(2) {
            let is_down = slot == offset - edits
                || (slot != offset + edits
                    && value_at(&furthest, slot - 1) < value_at(&furthest, slot + 1));
            let mut x = if is_down {
                value_at(&furthest, slot + 1)
            } else {
                value_at(&furthest, slot - 1) + 1
            };
            let mut y = (x + offset).saturating_sub(slot);
            let snake = old
                .get(x..)
                .unwrap_or_default()
                .iter()
                .zip(new.get(y..).unwrap_or_default())
                .take_while(|(a, b)| a == b)
                .count();
            x += snake;
            y += snake;
            let work = snake + 1;
            if work > *budget {
                return None;
            }
            *budget -= work;
            if let Some(value) = furthest.get_mut(slot) {
                *value = x;
            }
            if x >= old.len() && y >= new.len() {
                return Some(matches(&trace, old.len(), new.len()));
            }
        }
    }
    Some(Vec::new())
}

/// Walks the script back from its end, keeping each diagonal step. Slot `j`
/// of step `edits`'s window holds diagonal `j - edits - 1`.
fn matches(trace: &[Vec<usize>], old_end: usize, new_end: usize) -> Vec<(usize, usize)> {
    let (mut x, mut y) = (old_end, new_end);
    let mut pairs = Vec::new();
    for (edits, window) in trace.iter().enumerate().rev() {
        let slot = (x + edits + 1).saturating_sub(y);
        let is_down = slot == 1
            || (slot != 2 * edits + 1
                && value_at(window, slot.saturating_sub(1)) < value_at(window, slot + 1));
        let previous_slot = if is_down {
            slot + 1
        } else {
            slot.saturating_sub(1)
        };
        let (previous_x, previous_y) = if edits == 0 {
            (0, 0)
        } else {
            let previous_x = value_at(window, previous_slot);
            (
                previous_x,
                (previous_x + edits + 1).saturating_sub(previous_slot),
            )
        };
        while x > previous_x && y > previous_y {
            x -= 1;
            y -= 1;
            pairs.push((x, y));
        }
        (x, y) = (previous_x, previous_y);
    }
    pairs.reverse();
    pairs
}

fn value_at(values: &[usize], index: usize) -> usize {
    values.get(index).copied().unwrap_or(0)
}

fn unkept_ranges(tokens: &[Token], kept: &[bool]) -> Vec<Range<usize>> {
    tokens
        .iter()
        .zip(kept)
        .filter(|(_, is_kept)| !**is_kept)
        .map(|(token, _)| token.range.clone())
        .collect()
}

/// Touching ranges as one, so a changed run is one mark.
fn merged(ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    let mut merged: Vec<Range<usize>> = Vec::new();
    for range in ranges {
        match merged.last_mut() {
            Some(last) if last.end == range.start => last.end = range.end,
            _ => merged.push(range),
        }
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marked<'text>(old: &'text str, new: &'text str) -> (Vec<&'text str>, Vec<&'text str>) {
        let mut budget = COMPARED_PAIR_LIMIT;
        let WordDiffOutcome::Changed {
            old: old_parts,
            new: new_parts,
        } = changed_parts(old, new, &mut budget)
        else {
            panic!("not compared as an edit");
        };
        (texts_of(old, &old_parts), texts_of(new, &new_parts))
    }

    fn texts_of<'text>(text: &'text str, ranges: &[Range<usize>]) -> Vec<&'text str> {
        ranges.iter().map(|range| &text[range.clone()]).collect()
    }

    fn bounds_of(ranges: &[Range<usize>]) -> Vec<(usize, usize)> {
        ranges
            .iter()
            .map(|range| (range.start, range.end))
            .collect()
    }

    fn run<'text>(removed: &[&'text str], added: &[&'text str]) -> Vec<(RunSide, &'text str)> {
        let removed_lines = removed.iter().map(|text| (RunSide::Removed, *text));
        let added_lines = added.iter().map(|text| (RunSide::Added, *text));
        removed_lines.chain(added_lines).collect()
    }

    fn marked_text<'text>(lines: &[(RunSide, &'text str)]) -> Vec<Vec<&'text str>> {
        let marks = changed_parts_by_line(lines);
        lines
            .iter()
            .zip(&marks)
            .map(|((_, text), ranges)| texts_of(text, ranges))
            .collect()
    }

    fn rewritten_line(word: &str, line: usize) -> String {
        let words: Vec<String> = (0..60)
            .map(|index| format!("{word}{line}x{index}"))
            .collect();
        words.join(" ")
    }

    #[test]
    fn a_renamed_word_is_marked_whole_on_both_sides() {
        let (old, new) = marked(
            "  init(listing: FileTreeListing, reusing previous: Self?) {",
            "  init(listing: FileTreeListing, reusingChangesOf previous: Self?) {",
        );

        assert_eq!(old, ["reusing"]);
        assert_eq!(new, ["reusingChangesOf"]);
    }

    #[test]
    fn words_added_on_one_side_are_marked_there_alone() {
        let (old, new) = marked("for change in changes {", "for change in Self.changes {");

        assert!(old.is_empty());
        assert_eq!(new, ["Self."]);
    }

    #[test]
    fn a_thai_arabic_or_devanagari_word_is_marked_whole_with_its_combining_marks() {
        let renamed = [
            ("น้ำ", "น้อง"),
            ("قالوا\u{6DF}", "قاموا\u{6DF}"),
            ("हिन्दी", "हिन्दू"),
        ];

        for (word, renamed_to) in renamed {
            let old = format!("keep these {word} words");
            let new = format!("keep these {renamed_to} words");
            assert_eq!(marked(&old, &new), (vec![word], vec![renamed_to]));
        }
    }

    #[test]
    fn a_letter_of_any_script_weighs_as_much_in_the_share_two_texts_keep() {
        assert_eq!(
            marked("abcd 漢字漢", "abcd 仮名仮"),
            (vec!["漢字漢"], vec!["仮名仮"])
        );
    }

    #[test]
    fn text_rewritten_whole_is_a_rewrite_and_no_edit() {
        let mut budget = COMPARED_PAIR_LIMIT;

        let outcome = changed_parts("let total = counts[path]", "return nil", &mut budget);

        assert_eq!(outcome, WordDiffOutcome::Rewritten);
    }

    #[test]
    fn ranges_count_utf8_bytes_and_keep_accents_with_their_letter() {
        let old = "nom = \"cafe\u{301}\" // 名前";
        let new = "nom = \"the\u{301}\" // 名前";
        let mut budget = COMPARED_PAIR_LIMIT;

        let WordDiffOutcome::Changed {
            old: old_parts,
            new: new_parts,
        } = changed_parts(old, new, &mut budget)
        else {
            panic!("not compared as an edit");
        };

        assert_eq!(bounds_of(&old_parts), [(7, 13)]);
        assert_eq!(bounds_of(&new_parts), [(7, 12)]);
        assert_eq!(texts_of(old, &old_parts), ["cafe\u{301}"]);
        assert_eq!(texts_of(new, &new_parts), ["the\u{301}"]);
    }

    #[test]
    fn a_lone_dot_between_changed_words_leaves_one_mark() {
        let (old, new) = marked(
            "call first.second(value, other, more)",
            "call third.fourth(value, other, more)",
        );

        assert_eq!(old, ["first.second"]);
        assert_eq!(new, ["third.fourth"]);
    }

    #[test]
    fn a_symbol_between_changed_words_is_no_punctuation_and_parts_their_marks() {
        for symbol in ["=", "+", "<", "$", "|", "~", "^", "`", "→", "＋"] {
            let (old, new) = (
                format!("call first{symbol}second(value, other, more)"),
                format!("call third{symbol}fourth(value, other, more)"),
            );
            assert_eq!(marked(&old, &new).0, ["first", "second"], "{symbol}");
        }
    }

    #[test]
    fn comparisons_draw_on_one_shared_budget_and_stop_when_it_is_spent() {
        let mut budget = 30;

        let first = changed_parts("a b c d", "a x y d", &mut budget);
        let budget_after_first = budget;
        let second = changed_parts("a b c d e f g", "a t u v w x g", &mut budget);

        assert_ne!(first, WordDiffOutcome::TooLongToCompare);
        assert!(budget_after_first < 30);
        assert_eq!(second, WordDiffOutcome::TooLongToCompare);
    }

    #[test]
    fn a_shared_budget_runs_out_before_a_thousand_long_rewritten_line_pairs_end() {
        let mut budget = COMPARED_PAIR_LIMIT;

        let outcomes: Vec<WordDiffOutcome> = (0..1000)
            .map(|line| {
                let old = rewritten_line("old", line);
                let new = rewritten_line("new", line);
                changed_parts(&old, &new, &mut budget)
            })
            .collect();

        assert_eq!(outcomes.first(), Some(&WordDiffOutcome::Rewritten));
        assert_eq!(outcomes.last(), Some(&WordDiffOutcome::TooLongToCompare));
    }

    #[test]
    fn a_thousand_long_rewritten_line_pairs_are_marked_nowhere() {
        let removed: Vec<String> = (0..1000).map(|line| rewritten_line("old", line)).collect();
        let added: Vec<String> = (0..1000).map(|line| rewritten_line("new", line)).collect();
        let removed_texts: Vec<&str> = removed.iter().map(String::as_str).collect();
        let added_texts: Vec<&str> = added.iter().map(String::as_str).collect();

        let marks = changed_parts_by_line(&run(&removed_texts, &added_texts));

        assert_eq!(marks.len(), 2000);
        assert!(marks.iter().all(Vec::is_empty));
    }

    #[test]
    fn each_line_carries_the_words_of_its_run_that_changed() {
        let lines = [
            (RunSide::Other, "keep"),
            (RunSide::Removed, "let a = 1"),
            (RunSide::Removed, "let b = 2"),
            (RunSide::Added, "let a = 10"),
            (RunSide::Added, "let b = 20"),
            (RunSide::Added, "let c = 3"),
        ];

        let marks = changed_parts_by_line(&lines);

        let bounds: Vec<Vec<(usize, usize)>> = marks.iter().map(|line| bounds_of(line)).collect();
        assert_eq!(
            bounds,
            [
                vec![],
                vec![(8, 9)],
                vec![(8, 9)],
                vec![(8, 10)],
                vec![(8, 10)],
                vec![]
            ]
        );
    }

    #[test]
    fn words_a_rewrap_moved_between_lines_still_match_and_what_changed_is_marked() {
        let lines = run(
            &[
                "`Cargo.lock` TOML. The shebang is the file on disk's, which a unified diff",
                "lists after `HEAD`'s first line.",
            ],
            &[
                "`Cargo.lock` TOML, `Package.resolved`, `.prettierrc` and `.swift-format` JSON.",
                "The shebang is the file on disk's, which a unified diff lists after `HEAD`'s",
                "first line.",
            ],
        );

        let marked = marked_text(&lines);

        assert!(marked[0].is_empty());
        assert!(
            marked[2]
                .iter()
                .any(|part| part.contains("`Package.resolved`"))
        );
        assert!(!marked[3].iter().any(|part| part.contains("shebang")));
        assert!(marked[4].is_empty());
    }

    #[test]
    fn a_long_run_of_edited_lines_is_marked_line_by_line() {
        let removed: Vec<String> = (0..900)
            .map(|line| format!("let value{line} = compute(input: items[{line}], scale: 2)"))
            .collect();
        let added: Vec<String> = removed
            .iter()
            .map(|line| line.replace("scale: 2", "scale: 3"))
            .collect();
        let mut budget = COMPARED_PAIR_LIMIT;
        let joined = changed_parts(&removed.join("\n"), &added.join("\n"), &mut budget);
        let removed_texts: Vec<&str> = removed.iter().map(String::as_str).collect();
        let added_texts: Vec<&str> = added.iter().map(String::as_str).collect();

        let marked = marked_text(&run(&removed_texts, &added_texts));

        assert_eq!(joined, WordDiffOutcome::TooLongToCompare);
        assert!(
            marked
                .iter()
                .all(|parts| parts == &["2"] || parts == &["3"])
        );
    }

    #[test]
    fn a_changed_line_followed_by_new_lines_is_marked_and_the_new_lines_are_not() {
        let lines = run(
            &["let total = items.count"],
            &[
                "let total = items.count + 1",
                "print(total)",
                "log(total)",
                "return total",
            ],
        );

        let marked = marked_text(&lines);

        let expected: [Vec<&str>; 5] = [vec![], vec![" + 1"], vec![], vec![], vec![]];
        assert_eq!(marked, expected);
    }

    #[test]
    fn a_rewrap_that_only_moved_the_breaks_marks_nothing() {
        let lines = run(
            &["the quick brown fox", "jumps over the lazy dog"],
            &["the quick", "brown fox jumps over the lazy dog"],
        );

        assert!(changed_parts_by_line(&lines).iter().all(Vec::is_empty));
    }

    #[test]
    fn a_line_changed_whole_keeps_no_marks_in_a_crlf_file_either() {
        let lines = run(
            &["keep1 keep2 keep3\r", "old words\r", "keep4 keep5\r"],
            &["keep1 keep2 keep3\r", "new stuff\r", "keep4 keep5\r"],
        );

        assert!(changed_parts_by_line(&lines).iter().all(Vec::is_empty));
    }

    #[test]
    fn a_line_changed_whole_but_for_an_ideographic_space_keeps_no_marks() {
        let lines = run(
            &["keep1 keep2 keep3", "\u{3000}old words"],
            &["keep1 keep2 keep3", "\u{3000}new stuff"],
        );

        assert!(changed_parts_by_line(&lines).iter().all(Vec::is_empty));
    }

    #[test]
    fn removed_lines_with_no_added_run_after_them_are_marked_nowhere() {
        let lines = [
            (RunSide::Removed, "let a = 1"),
            (RunSide::Other, "keep"),
            (RunSide::Added, "let a = 2"),
        ];

        assert!(changed_parts_by_line(&lines).iter().all(Vec::is_empty));
    }
}
