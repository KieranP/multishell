//! The name in what an agent printed: its first line with words, quotes,
//! markdown, escapes and a label taken off, cut to fit a sidebar row.

use multishell_core::shared::printable_text::printable;
use unicode_segmentation::UnicodeSegmentation;

/// Two lines of a narrow sidebar row; the name truncates past it anyway.
const MAXIMUM_LENGTH: usize = 48;
/// Past this an agent's error is a stack trace, and the tooltip a wall.
const SHOWN_ERROR_LENGTH: usize = 300;
const QUOTE_PAIRS: [(char, char); 5] =
    [('"', '"'), ('\'', '\''), ('“', '”'), ('‘', '’'), ('«', '»')];
const MARKDOWN_MARKS: [char; 3] = ['*', '_', '`'];
const LABEL: &str = "name";

pub(super) fn name_from(reply: &str) -> Option<String> {
    printable(reply)
        .lines()
        .map(cleaned)
        .find(|line| line.chars().any(char::is_alphanumeric))
        .map(|name| cut(&name))
}

fn cleaned(line: &str) -> String {
    if line.trim().starts_with("```") {
        return String::new();
    }
    let mut text = without_label(without_list_mark(line)).trim().to_owned();
    // In any order: `"Billing export".` and `**"Billing export."**` alike.
    while let Some(stripped) = without_full_stop(&text)
        .or_else(|| without_markdown(&text))
        .or_else(|| without_quotes(&text))
    {
        text = stripped;
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `# `, `- `, `* `, `+ `, `1. ` or `1) ` and the space after it.
fn without_list_mark(line: &str) -> &str {
    let trimmed = line.trim_start();
    let digits = trimmed.chars().take_while(char::is_ascii_digit).count();
    let mark = if digits > 0 {
        trimmed[digits..]
            .starts_with(['.', ')'])
            .then_some(digits + 1)
    } else if trimmed.starts_with('#') {
        Some(trimmed.chars().take_while(|it| *it == '#').count())
    } else {
        trimmed.starts_with(['-', '*', '+']).then_some(1)
    };
    match mark {
        Some(length) if trimmed[length..].starts_with(char::is_whitespace) => {
            trimmed[length..].trim_start()
        }
        _ => line,
    }
}

/// `Name:` in any case, its markdown marks with it: `**Name:**`, `__Name__:`.
fn without_label(line: &str) -> &str {
    let is_mark = |it: char| it == '*' || it == '_';
    let rest = line.trim_start().trim_start_matches(is_mark);
    let Some(word) = rest.get(..LABEL.len()) else {
        return line;
    };
    if !word.eq_ignore_ascii_case(LABEL) {
        return line;
    }
    let rest = rest[LABEL.len()..].trim_start_matches(is_mark).trim_start();
    match rest.strip_prefix(':') {
        Some(after) => after.trim_start_matches(is_mark).trim_start(),
        None => line,
    }
}

fn without_full_stop(text: &str) -> Option<String> {
    Some(text.strip_suffix('.')?.trim().to_owned())
}

/// Equal runs of one mark at both ends, so `**kwargs` and `__init__` inside
/// a name stay.
fn without_markdown(text: &str) -> Option<String> {
    let mark = text
        .chars()
        .next()
        .filter(|it| MARKDOWN_MARKS.contains(it))?;
    let leading = text.chars().take_while(|it| *it == mark).count();
    let trailing = text.chars().rev().take_while(|it| *it == mark).count();
    if leading != trailing || text.chars().count() <= 2 * leading {
        return None;
    }
    let inner = &text[leading * mark.len_utf8()..text.len() - trailing * mark.len_utf8()];
    Some(inner.trim().to_owned())
}

/// Only a pair around the whole name, so `"Foo" and "Bar"` keeps its four.
fn without_quotes(text: &str) -> Option<String> {
    let characters: Vec<char> = text.chars().collect();
    let (&first, &last) = (characters.first()?, characters.last()?);
    if characters.len() < 2 || !QUOTE_PAIRS.contains(&(first, last)) {
        return None;
    }
    let inner = &characters[1..characters.len() - 1];
    let closes_early = inner
        .iter()
        .enumerate()
        .any(|(index, it)| *it == last && !is_apostrophe(index, inner));
    if closes_early {
        return None;
    }
    Some(inner.iter().collect::<String>().trim().to_owned())
}

/// `'` or `’` between two letters, as in `user's`, which closes no quote.
fn is_apostrophe(index: usize, text: &[char]) -> bool {
    index > 0
        && index + 1 < text.len()
        && text[index - 1].is_alphabetic()
        && text[index + 1].is_alphabetic()
}

/// Between words where one ends within the bound.
fn cut(name: &str) -> String {
    let graphemes: Vec<&str> = name.graphemes(true).collect();
    if graphemes.len() <= MAXIMUM_LENGTH {
        return name.to_owned();
    }
    let head = &graphemes[..MAXIMUM_LENGTH];
    if graphemes[MAXIMUM_LENGTH] == " " {
        return head.concat();
    }
    match head.iter().rposition(|it| *it == " ") {
        Some(last_space) => head[..last_space].concat(),
        None => head.concat(),
    }
}

/// The last whole lines that fit: a CLI prints its banner first and the
/// error last, as Codex does on standard error.
pub(super) fn ending(said: &str) -> String {
    let characters: Vec<char> = said.chars().collect();
    if characters.len() <= SHOWN_ERROR_LENGTH {
        return said.to_owned();
    }
    let start = characters.len() - SHOWN_ERROR_LENGTH;
    let tail = &characters[start..];
    if characters[start - 1] == '\n' {
        return tail.iter().collect();
    }
    match tail.iter().position(|it| *it == '\n') {
        Some(line_start) if line_start + 1 < tail.len() => tail[line_start + 1..].iter().collect(),
        _ => tail.iter().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(reply: &str) -> Option<String> {
        name_from(reply)
    }

    #[test]
    fn only_the_first_line_with_words_is_taken() {
        assert_eq!(
            name("\n\n  Billing export  \nThis branch adds CSV export.").as_deref(),
            Some("Billing export")
        );
    }

    #[test]
    fn quotes_markdown_a_label_and_a_full_stop_go() {
        for reply in [
            "\"Billing export\"",
            "'Billing export'",
            "“Billing export”",
            "`Billing export`",
            "**Billing export**",
            "*Billing export*",
            "# Billing export",
            "- Billing export",
            "1. Billing export",
            "Name: Billing export",
            "Billing export.",
            "« Billing export »",
            "\"Billing export\".",
            "**\"Billing export\"**",
        ] {
            assert_eq!(name(reply).as_deref(), Some("Billing export"), "{reply}");
        }
    }

    #[test]
    fn runs_of_space_inside_the_name_become_one() {
        assert_eq!(name("Billing\t  export").as_deref(), Some("Billing export"));
    }

    #[test]
    fn a_long_reply_is_cut_at_a_word_within_the_bound() {
        let reply = "Rework the billing export so finance can pull monthly CSV reports quickly";
        let cut = name(reply).unwrap();
        assert!(cut.chars().count() <= MAXIMUM_LENGTH);
        assert!(reply.starts_with(&cut));
        assert!(!cut.ends_with(' '));
        assert!(reply[cut.len()..].starts_with(' '));
    }

    #[test]
    fn a_long_word_with_no_space_is_cut_at_the_bound() {
        assert_eq!(name(&"x".repeat(200)).unwrap().len(), MAXIMUM_LENGTH);
    }

    #[test]
    fn a_reply_with_no_words_is_no_name() {
        for reply in ["", "  \n\n", "\"\"", "**", "Name:"] {
            assert_eq!(name(reply), None, "{reply:?}");
        }
    }

    #[test]
    fn a_line_of_only_marks_or_a_fence_is_skipped_for_the_next_with_words() {
        for reply in [
            "```\nBilling export\n```",
            "```text\nBilling export\n```",
            "***\nBilling export",
            "---\nBilling export",
        ] {
            assert_eq!(name(reply).as_deref(), Some("Billing export"), "{reply}");
        }
    }

    #[test]
    fn escape_sequences_and_control_characters_go() {
        assert_eq!(
            name("\u{1b}[1mBilling export\u{1b}[0m\u{7}").as_deref(),
            Some("Billing export")
        );
    }

    #[test]
    fn marks_inside_the_name_stay() {
        assert_eq!(
            name("Fix __init__ handling").as_deref(),
            Some("Fix __init__ handling")
        );
        assert_eq!(
            name("Pass **kwargs through").as_deref(),
            Some("Pass **kwargs through")
        );
    }

    #[test]
    fn two_quoted_phrases_keep_their_quotes() {
        assert_eq!(
            name("\"Foo\" and \"Bar\"").as_deref(),
            Some("\"Foo\" and \"Bar\"")
        );
    }

    #[test]
    fn a_bold_label_goes_with_its_marks() {
        assert_eq!(
            name("**Name:** Billing export").as_deref(),
            Some("Billing export")
        );
        assert_eq!(
            name("__Name__: Billing export").as_deref(),
            Some("Billing export")
        );
    }

    #[test]
    fn an_apostrophe_inside_single_quotes_lets_them_go() {
        assert_eq!(
            name("'Fix user's avatar upload'").as_deref(),
            Some("Fix user's avatar upload")
        );
        assert_eq!(
            name("‘Fix user’s avatar’").as_deref(),
            Some("Fix user’s avatar")
        );
    }

    #[test]
    fn a_tail_starting_at_a_line_keeps_that_line() {
        let error = "Error: quota exceeded for model X";
        let said = format!(
            "{}\n{error}\n{}",
            "b".repeat(99),
            "t".repeat(SHOWN_ERROR_LENGTH - error.len() - 1)
        );
        assert!(ending(&said).contains(error));
    }

    #[test]
    fn the_failure_shown_is_the_end_of_what_the_agent_said() {
        let preamble: Vec<String> = (1..=20)
            .map(|index| format!("banner line {index} with workdir and model"))
            .collect();
        let shown = ending(&format!("{}\nError: not logged in", preamble.join("\n")));
        assert!(shown.contains("not logged in"));
        assert!(!shown.contains("banner line 1 "));
    }
}
