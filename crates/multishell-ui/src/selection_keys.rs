//! Where the keys that go by a word land, and what Shift keeps selected, for a
//! field and for text drawn elsewhere alike.

use std::ops::Range;

use multishell_platform::dictionary_words;
use unicode_segmentation::UnicodeSegmentation;

/// Shift with a key that goes to an end keeps all that was selected in AppKit,
/// where GTK moves the caret's end past it.
pub const KEEPS_SELECTION_TO_AN_END: bool = cfg!(target_os = "macos");

/// `None` with no word before `offset`.
pub fn previous_word_start(text: &str, offset: usize) -> Option<usize> {
    word_segments(text)
        .into_iter()
        .rfind(|segment| segment.start < offset && holds_a_word(text, segment))
        .map(|segment| segment.start)
}

/// `None` with no word past `offset`.
pub fn next_word_end(text: &str, offset: usize) -> Option<usize> {
    word_segments(text)
        .into_iter()
        .find(|segment| segment.end > offset && holds_a_word(text, segment))
        .map(|segment| segment.end)
}

/// A segment a word move stops at, rather than a run of spaces or marks.
fn holds_a_word(text: &str, segment: &Range<usize>) -> bool {
    let segment = text.get(segment.clone()).unwrap_or_default();
    segment.contains(char::is_alphanumeric)
}

/// The word, run of spaces or mark a double click at `offset` chooses of `line`; past its end,
/// the last one.
pub fn word_around(line: &str, offset: usize) -> Range<usize> {
    let mut last = None;
    for segment in word_segments(line) {
        if offset < segment.end {
            return segment;
        }
        last = Some(segment);
    }
    last.unwrap_or(offset..offset)
}

/// All of `text` in order, as words and the runs of spaces and marks between them.
fn word_segments(text: &str) -> Vec<Range<usize>> {
    let mut segments = Vec::new();
    let mut unspaced: Vec<Range<usize>> = Vec::new();
    for (start, segment) in text.split_word_bound_indices() {
        let range = start..start + segment.len();
        if segment.chars().any(is_written_without_spaces) {
            unspaced.push(range);
        } else {
            segments.append(&mut in_dictionary_words(text, &mut unspaced));
            segments.push(range);
        }
    }
    segments.append(&mut in_dictionary_words(text, &mut unspaced));
    segments
}

/// A run of neighbouring segments by the system's dictionary, or as it was where there is none.
fn in_dictionary_words(text: &str, run: &mut Vec<Range<usize>>) -> Vec<Range<usize>> {
    let run = std::mem::take(run);
    let (Some(first), Some(last)) = (run.first(), run.last()) else {
        return run;
    };
    let whole = first.start..last.end;
    let Some(words) = text.get(whole.clone()).and_then(dictionary_words) else {
        return run;
    };
    let mut segments = Vec::new();
    let mut end = whole.start;
    for word in words {
        let word = whole.start + word.start..whole.start + word.end;
        if end < word.start {
            segments.push(end..word.start);
        }
        end = word.end;
        segments.push(word);
    }
    if end < whole.end {
        segments.push(end..whole.end);
    }
    segments
}

/// Thai, Lao, Burmese, Khmer, kana and Chinese characters, whose words no rule of characters
/// alone tells apart.
fn is_written_without_spaces(character: char) -> bool {
    matches!(character,
        '\u{0E00}'..='\u{0EFF}'
        | '\u{1000}'..='\u{109F}'
        | '\u{1780}'..='\u{17FF}'
        | '\u{3005}'
        | '\u{3040}'..='\u{30FF}'
        | '\u{31F0}'..='\u{31FF}'
        | '\u{3400}'..='\u{4DBF}'
        | '\u{4E00}'..='\u{9FFF}'
        | '\u{F900}'..='\u{FAFF}'
        | '\u{FF66}'..='\u{FF9F}'
        | '\u{20000}'..='\u{3FFFF}')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segments(text: &str) -> Vec<&str> {
        let ranges = word_segments(text).into_iter();
        ranges.map(|range| &text[range]).collect()
    }

    #[test]
    fn text_with_spaces_is_split_at_its_spaces_and_marks() {
        assert_eq!(
            segments("git push, now"),
            ["git", " ", "push", ",", " ", "now"]
        );
        assert_eq!(segments(""), Vec::<&str>::new());
    }

    #[test]
    fn a_double_click_takes_the_word_spaces_or_mark_it_is_on_and_the_last_past_the_end() {
        let line = "git  push,";
        let taken = |offset| &line[word_around(line, offset)];

        assert_eq!(
            [0, 2, 3, 4, 5].map(taken),
            ["git", "git", "  ", "  ", "push"]
        );
        assert_eq!([9, 10, 99].map(taken), [","; 3]);
        assert_eq!(word_around("", 0), 0..0);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn chinese_japanese_and_thai_are_split_into_the_words_of_the_systems_dictionary() {
        assert_eq!(segments("我们在北京"), ["我们", "在", "北京"]);
        assert_eq!(
            segments("run 勉強する。"),
            ["run", " ", "勉強", "する", "。"]
        );
        assert_eq!(segments("ง่ายมาก"), ["ง่าย", "มาก"]);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_word_move_in_chinese_goes_by_the_whole_word() {
        let text = "在北京";

        assert_eq!(previous_word_start(text, text.len()), Some("在".len()));
        assert_eq!(next_word_end(text, "在".len()), Some(text.len()));
    }
}
