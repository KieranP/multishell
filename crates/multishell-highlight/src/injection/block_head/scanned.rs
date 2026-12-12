use std::collections::HashSet;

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
pub(super) fn is_word(unit: char) -> bool {
    !unit.is_ascii() || unit.is_ascii_alphanumeric() || matches!(unit, '_' | '$')
}

/// JavaScript's line ends, which close a `//` comment and stop a regex.
fn is_line_end(unit: char) -> bool {
    matches!(unit, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// HTML's ASCII whitespace alone; JavaScript's U+000B, U+00A0 and U+FEFF are not in it, so a
/// head spaced with them is not cut.
fn is_whitespace(unit: char) -> bool {
    matches!(unit, ' ' | '\t' | '\n' | '\u{0C}' | '\r')
}

fn ends_operand(unit: char) -> bool {
    is_word(unit) || matches!(unit, ')' | ']' | '}' | '"' | '\'' | '`')
}

fn is_quote(unit: char) -> bool {
    matches!(unit, '"' | '\'' | '`')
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
    /// Opens on `unit` when closed; when open, closes on its quote unescaped.
    fn read(&mut self, unit: char) {
        let Some(open) = self.quote else {
            self.quote = Some(unit);
            return;
        };
        if self.is_escaped {
            self.is_escaped = false;
        } else if unit == '\\' {
            self.is_escaped = true;
        } else if unit == open {
            self.quote = None;
        }
    }
}

/// A block head's characters, comments blanked, with the brackets that quotes and regexes hide;
/// a quote left open, as by a regex read as division, rescans with quotes as text.
pub(super) struct Scanned {
    units: Vec<char>,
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
        let units: Vec<char> = head.chars().collect();
        let mut scanned = Self::unscanned(units.clone(), bytes);
        if !scanned.scan(true) {
            let bytes = std::mem::take(&mut scanned.bytes);
            scanned = Self::unscanned(units, bytes);
            scanned.scan(false);
        }
        scanned
    }

    fn unscanned(units: Vec<char>, bytes: Vec<usize>) -> Self {
        let len = units.len();
        Self {
            units,
            bytes,
            depths: vec![None; len],
            opening_parentheses: vec![None; len],
        }
    }

    pub(super) fn units(&self) -> &[char] {
        &self.units
    }

    pub(super) fn len(&self) -> usize {
        self.units.len()
    }

    /// The byte offset of character `index`, the head's length past the last.
    pub(super) fn byte(&self, index: usize) -> usize {
        self.bytes[index]
    }

    pub(super) fn depth(&self, index: usize) -> Option<usize> {
        self.depths[index]
    }

    pub(super) fn opening_parenthesis_of(&self, closing: usize) -> Option<usize> {
        self.opening_parentheses[closing]
    }

    pub(super) fn last_non_whitespace_before(&self, end: usize) -> Option<usize> {
        self.units[..end]
            .iter()
            .rposition(|&unit| !is_whitespace(unit))
    }

    pub(super) fn first_non_whitespace_from(&self, start: usize) -> Option<usize> {
        self.units[start..]
            .iter()
            .position(|&unit| !is_whitespace(unit))
            .map(|offset| start + offset)
    }

    /// Whether every quote closed; with quotes unread none is left open.
    fn scan(&mut self, reads_quotes: bool) -> bool {
        let text = self.units.clone();
        let mut depth: usize = 0;
        let mut open_brackets: Vec<usize> = Vec::new();
        let mut string = OpenString::default();
        let mut previous: Option<usize> = None;
        let mut unclosed_regexes: HashSet<RegexScanPoint> = HashSet::new();
        let mut index = 0;
        while index < text.len() {
            let unit = text[index];
            if string.quote.is_some() || (reads_quotes && is_quote(unit)) {
                string.read(unit);
                previous = Some(index);
                index += 1;
                continue;
            }
            if let Some(end) = comment_end(&text, index) {
                for blank in index..end {
                    self.units[blank] = ' ';
                    self.depths[blank] = Some(depth);
                }
                index = end;
                continue;
            }
            // A regex hides what it holds as a string does, its `//` being no comment.
            if unit == '/'
                && self.starts_regex(previous)
                && let Some(end) = regex_end(&text, index, &mut unclosed_regexes)
            {
                previous = Some(end - 1);
                index = end;
                continue;
            }
            if matches!(unit, ')' | ']' | '}') {
                depth = depth.saturating_sub(1);
                if let Some(open) = open_brackets.pop()
                    && unit == ')'
                    && text[open] == '('
                {
                    self.opening_parentheses[index] = Some(open);
                }
            }
            self.depths[index] = Some(depth);
            if matches!(unit, '(' | '[' | '{') {
                depth += 1;
                open_brackets.push(index);
            }
            if !is_whitespace(unit) {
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
        if self.depths[index].is_none() {
            return true;
        }
        let units = &self.units;
        let before = |back: usize| index.checked_sub(back).map(|at| units[at]);
        match units[index] {
            '!' => before(1).is_some_and(ends_operand),
            // `Promise<X[]>` has no space before its `>`, where `a > b` has one.
            '>' => before(1).is_some_and(|unit| ends_operand(unit) || unit == '>'),
            unit @ ('+' | '-') => before(1) == Some(unit) && before(2).is_some_and(ends_operand),
            ')' => !self.closes_condition(index),
            unit if is_word(unit) => self
                .word_ending_at(index)
                .is_none_or(|word| !KEYWORDS_BEFORE_EXPRESSION.contains(&word.as_str())),
            unit => ends_operand(unit),
        }
    }

    /// Whether the `)` at `index` closes the condition of an `if`, `while`, `for` or `with`.
    fn closes_condition(&self, index: usize) -> bool {
        let Some(open) = self.opening_parentheses[index] else {
            return false;
        };
        self.last_non_whitespace_before(open)
            .filter(|&before| is_word(self.units[before]))
            .and_then(|before| self.word_ending_at(before))
            .is_some_and(|word| CONDITION_KEYWORDS.contains(&word.as_str()))
    }

    /// The word ending at `index`; `None` after a `.`, where `api.new` is a property.
    fn word_ending_at(&self, index: usize) -> Option<String> {
        let start = self.units[..=index]
            .iter()
            .rposition(|&unit| !is_word(unit))
            .map_or(0, |offset| offset + 1);
        if start > 0 && self.units[start - 1] == '.' {
            return None;
        }
        Some(self.units[start..=index].iter().collect())
    }
}

/// Past the regex's closing `/`, not one escaped or in a `[…]` class, and its flags; `None`
/// where the line ends first. `unclosed`: see Docs/design/files/syntax-highlighting.md.
fn regex_end(text: &[char], start: usize, unclosed: &mut HashSet<RegexScanPoint>) -> Option<usize> {
    let mut is_escaped = false;
    let mut is_in_class = false;
    let mut passed = Vec::new();
    for (index, &unit) in text.iter().enumerate().skip(start + 1) {
        if !is_escaped {
            let point = RegexScanPoint { index, is_in_class };
            if unclosed.contains(&point) {
                break;
            }
            passed.push(point);
        }
        if is_escaped {
            is_escaped = false;
        } else if unit == '\\' {
            is_escaped = true;
        } else if is_line_end(unit) {
            break;
        } else if unit == '[' || unit == ']' {
            is_in_class = unit == '[';
        } else if unit == '/' && !is_in_class {
            return Some(
                text[index + 1..]
                    .iter()
                    .position(|&flag| !is_word(flag))
                    .map_or(text.len(), |offset| index + 1 + offset),
            );
        }
    }
    unclosed.extend(passed);
    None
}

/// Where a `//` or `/*` comment starting at `index` ends; `None` if none starts.
fn comment_end(text: &[char], index: usize) -> Option<usize> {
    if text[index] != '/' {
        return None;
    }
    let body = index + 2;
    match text.get(index + 1) {
        Some('/') => Some(
            text[body..]
                .iter()
                .position(|&unit| is_line_end(unit))
                .map_or(text.len(), |offset| body + offset),
        ),
        Some('*') => Some(
            text.get(body..)
                .and_then(|rest| rest.windows(2).position(|pair| pair == ['*', '/']))
                .map_or(text.len(), |offset| body + offset + 2),
        ),
        _ => None,
    }
}
