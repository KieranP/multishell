use std::collections::HashSet;

use crate::bytes::index_where;

/// JavaScript's keywords an expression follows, so a `/` after one starts a regex.
const KEYWORDS_BEFORE_EXPRESSION: [&str; 13] = [
    "await",
    "case",
    "delete",
    "do",
    "else",
    "in",
    "instanceof",
    "new",
    "return",
    "throw",
    "typeof",
    "void",
    "yield",
];

const CONDITION_KEYWORDS: [&str; 4] = ["for", "if", "while", "with"];

/// Letters, digits, `_` and `$`, any non-ASCII character counting as a letter.
pub(super) fn is_word(character: char) -> bool {
    !character.is_ascii() || character.is_ascii_alphanumeric() || matches!(character, '_' | '$')
}

/// JavaScript's line ends, which close a `//` comment and stop a regex.
fn is_line_end(character: char) -> bool {
    matches!(character, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

fn ends_operand(character: char) -> bool {
    is_word(character) || matches!(character, ')' | ']' | '}' | '"' | '\'' | '`')
}

fn is_quote(character: char) -> bool {
    matches!(character, '"' | '\'' | '`')
}

/// Where a regex scan stands at a character outside an escape: what follows is fixed by it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct RegexScanPoint {
    index: usize,
    is_in_class: bool,
}

/// A quoted string read a character at a time, its escapes included.
#[derive(Default)]
struct OpenString {
    quote: Option<char>,
    is_escaped: bool,
}

impl OpenString {
    /// Opens on `character` when closed; when open, closes on its quote unescaped.
    fn read(&mut self, character: char) {
        let Some(open) = self.quote else {
            self.quote = Some(character);
            return;
        };
        if self.is_escaped {
            self.is_escaped = false;
        } else if character == '\\' {
            self.is_escaped = true;
        } else if character == open {
            self.quote = None;
        }
    }
}

/// A block head's characters, comments blanked, with the brackets that quotes and regexes hide;
/// a quote left open, as by a regex read as division, rescans with quotes as text.
pub(super) struct Scanned {
    characters: Vec<char>,
    /// Each character's byte offset in the head, its length last.
    bytes: Vec<usize>,
    /// `None` for a character in a string or a regex.
    depths: Vec<Option<usize>>,
    opening_parentheses: Vec<Option<usize>>,
}

impl Scanned {
    pub(super) fn new(head: &str) -> Self {
        let bytes = head
            .char_indices()
            .map(|(offset, _)| offset)
            .chain([head.len()])
            .collect();
        let characters: Vec<char> = head.chars().collect();
        let mut scanned = Self::unscanned(characters.clone(), bytes);
        if !scanned.scan(true) {
            let bytes = std::mem::take(&mut scanned.bytes);
            scanned = Self::unscanned(characters, bytes);
            scanned.scan(false);
        }
        scanned
    }

    fn unscanned(characters: Vec<char>, bytes: Vec<usize>) -> Self {
        let len = characters.len();
        Self {
            characters,
            bytes,
            depths: vec![None; len],
            opening_parentheses: vec![None; len],
        }
    }

    pub(super) fn characters(&self) -> &[char] {
        &self.characters
    }

    pub(super) fn len(&self) -> usize {
        self.characters.len()
    }

    /// The byte offset of character `index`, the head's length past the last.
    pub(super) fn byte(&self, index: usize) -> usize {
        let past_the_last = self.bytes.last().copied().unwrap_or_default();
        self.bytes.get(index).copied().unwrap_or(past_the_last)
    }

    pub(super) fn depth(&self, index: usize) -> Option<usize> {
        *self.depths.get(index)?
    }

    pub(super) fn opening_parenthesis_of(&self, closing: usize) -> Option<usize> {
        *self.opening_parentheses.get(closing)?
    }

    /// ASCII whitespace alone counts, so a head spaced with JavaScript's U+000B, U+00A0 or
    /// U+FEFF is not cut.
    pub(super) fn last_non_whitespace_before(&self, end: usize) -> Option<usize> {
        let before = self.characters.get(..end).unwrap_or(&self.characters);
        before
            .iter()
            .rposition(|&character| !character.is_ascii_whitespace())
    }

    pub(super) fn first_non_whitespace_from(&self, start: usize) -> Option<usize> {
        let start_of_text = index_where(&self.characters, start, |character| {
            !character.is_ascii_whitespace()
        });
        (start_of_text < self.len()).then_some(start_of_text)
    }

    /// Whether every quote closed; with quotes unread none is left open.
    fn scan(&mut self, reads_quotes: bool) -> bool {
        let text = self.characters.clone();
        let mut depth: usize = 0;
        let mut open_brackets: Vec<usize> = Vec::new();
        let mut string = OpenString::default();
        let mut previous: Option<usize> = None;
        let mut unclosed_regexes: HashSet<RegexScanPoint> = HashSet::new();
        let mut index = 0;
        while let Some(&character) = text.get(index) {
            if string.quote.is_some() || (reads_quotes && is_quote(character)) {
                string.read(character);
                previous = Some(index);
                index += 1;
                continue;
            }
            if let Some(end) = comment_end(&text, index) {
                let characters = self.characters.iter_mut().zip(&mut self.depths);
                for (character, character_depth) in characters.take(end).skip(index) {
                    *character = ' ';
                    *character_depth = Some(depth);
                }
                index = end;
                continue;
            }
            // A regex hides what it holds as a string does, its `//` being no comment.
            if character == '/'
                && self.starts_regex(previous)
                && let Some(end) = regex_end(&text, index, &mut unclosed_regexes)
            {
                previous = Some(end - 1);
                index = end;
                continue;
            }
            if matches!(character, ')' | ']' | '}') {
                depth = depth.saturating_sub(1);
                if let Some(open) = open_brackets.pop()
                    && character == ')'
                    && text.get(open) == Some(&'(')
                    && let Some(opening) = self.opening_parentheses.get_mut(index)
                {
                    *opening = Some(open);
                }
            }
            if let Some(character_depth) = self.depths.get_mut(index) {
                *character_depth = Some(depth);
            }
            if matches!(character, '(' | '[' | '{') {
                depth += 1;
                open_brackets.push(index);
            }
            if !character.is_ascii_whitespace() {
                previous = Some(index);
            }
            index += 1;
        }
        string.quote.is_none()
    }

    /// A `/` divides where an expression has just ended, `a!/2` and `{}/2` too, and starts a
    /// regex anywhere else, `typeof /x/` included.
    fn starts_regex(&self, previous: Option<usize>) -> bool {
        previous.is_none_or(|previous| !self.ends_expression(previous))
    }

    /// Whether the character at `index` closes an expression: a string, a regex, a postfix `!`,
    /// `++` or `--` and a generic's `>` do, `return` and an `if (…)` condition do not.
    pub(super) fn ends_expression(&self, index: usize) -> bool {
        if self.depth(index).is_none() {
            return true;
        }
        let characters = &self.characters;
        let before = |back: usize| characters.get(index.checked_sub(back)?).copied();
        let Some(&character) = characters.get(index) else {
            return true;
        };
        match character {
            '!' => before(1).is_some_and(ends_operand),
            // `Promise<X[]>` has no space before its `>`, where `a > b` has one.
            '>' => before(1).is_some_and(|character| ends_operand(character) || character == '>'),
            character @ ('+' | '-') => {
                before(1) == Some(character) && before(2).is_some_and(ends_operand)
            }
            ')' => !self.closes_condition(index),
            character if is_word(character) => self
                .word_ending_at(index)
                .is_none_or(|word| !KEYWORDS_BEFORE_EXPRESSION.contains(&word.as_str())),
            character => ends_operand(character),
        }
    }

    /// Whether the `)` at `index` closes the condition of an `if`, `while`, `for` or `with`.
    fn closes_condition(&self, index: usize) -> bool {
        let Some(open) = self.opening_parenthesis_of(index) else {
            return false;
        };
        self.last_non_whitespace_before(open)
            .filter(|&before| self.characters.get(before).copied().is_some_and(is_word))
            .and_then(|before| self.word_ending_at(before))
            .is_some_and(|word| CONDITION_KEYWORDS.contains(&word.as_str()))
    }

    /// The word ending at `index`; `None` after a `.`, where `api.new` is a property.
    fn word_ending_at(&self, index: usize) -> Option<String> {
        let mut from_the_end = self
            .characters
            .get(..=index)?
            .rsplitn(2, |&character| !is_word(character));
        let word = from_the_end.next()?;
        let before = from_the_end.next().map(<[char]>::len);
        if before.and_then(|at| self.characters.get(at)) == Some(&'.') {
            return None;
        }
        Some(word.iter().collect())
    }
}

/// Past the regex's closing `/`, not one escaped or in a `[…]` class, and its flags; `None`
/// where the line ends first. `unclosed`: see docs/design/files/syntax-highlighting.md.
fn regex_end(text: &[char], start: usize, unclosed: &mut HashSet<RegexScanPoint>) -> Option<usize> {
    let mut is_escaped = false;
    let mut is_in_class = false;
    let mut passed = Vec::new();
    for (index, &character) in text.iter().enumerate().skip(start + 1) {
        if !is_escaped {
            let point = RegexScanPoint { index, is_in_class };
            if unclosed.contains(&point) {
                break;
            }
            passed.push(point);
        }
        if is_escaped {
            is_escaped = false;
        } else if character == '\\' {
            is_escaped = true;
        } else if is_line_end(character) {
            break;
        } else if character == '[' || character == ']' {
            is_in_class = character == '[';
        } else if character == '/' && !is_in_class {
            return Some(index_where(text, index + 1, |flag| !is_word(flag)));
        }
    }
    unclosed.extend(passed);
    None
}

/// Where a `//` or `/*` comment starting at `index` ends; `None` if none starts.
fn comment_end(text: &[char], index: usize) -> Option<usize> {
    if text.get(index) != Some(&'/') {
        return None;
    }
    let body = index + 2;
    match text.get(index + 1) {
        Some('/') => Some(index_where(text, body, is_line_end)),
        Some('*') => Some(
            text.get(body..)
                .and_then(|rest| rest.windows(2).position(|pair| pair == ['*', '/']))
                .map_or(text.len(), |offset| body + offset + 2),
        ),
        _ => None,
    }
}
