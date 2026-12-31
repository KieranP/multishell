//! HTML character references in an attribute's code, decoded so `&quot;` reads as `"` and
//! `&amp;&amp;` as `&&`, each decoded byte keeping its reference's offset.

use std::ops::Range;

/// The longest name `named` knows, `DiacriticalGrave`.
const LONGEST_NAME: usize = 16;

/// HTML's names for ASCII punctuation, tab and newline, which change how code parses, and
/// `&nbsp;`; the rest of its 2,000 names stay as written.
fn named(name: &str) -> Option<char> {
    Some(match name {
        "Tab" => '\t',
        "NewLine" => '\n',
        "excl" => '!',
        "quot" | "QUOT" => '"',
        "num" => '#',
        "dollar" => '$',
        "percnt" => '%',
        "amp" | "AMP" => '&',
        "apos" => '\'',
        "lpar" => '(',
        "rpar" => ')',
        "ast" | "midast" => '*',
        "plus" => '+',
        "comma" => ',',
        "period" => '.',
        "sol" => '/',
        "colon" => ':',
        "semi" => ';',
        "lt" | "LT" => '<',
        "equals" => '=',
        "gt" | "GT" => '>',
        "quest" => '?',
        "commat" => '@',
        "lsqb" | "lbrack" => '[',
        "bsol" => '\\',
        "rsqb" | "rbrack" => ']',
        "Hat" => '^',
        "lowbar" | "UnderBar" => '_',
        "grave" | "DiacriticalGrave" => '`',
        "lcub" | "lbrace" => '{',
        "verbar" | "vert" | "VerticalLine" => '|',
        "rcub" | "rbrace" => '}',
        "nbsp" => '\u{A0}',
        _ => return None,
    })
}

/// The few HTML also reads with no `;` where no letter, digit or `=` follows: `a &amp&amp b`.
fn is_legacy(name: &str) -> bool {
    matches!(
        name,
        "quot" | "QUOT" | "amp" | "AMP" | "lt" | "LT" | "gt" | "GT" | "nbsp"
    )
}

/// HTML reads `&#128;` to `&#159;` as windows-1252 would; the five it leaves undefined stand
/// for themselves.
fn windows_1252(value: u32) -> Option<char> {
    Some(match value {
        0x80 => '\u{20AC}',
        0x82 => '\u{201A}',
        0x83 => '\u{0192}',
        0x84 => '\u{201E}',
        0x85 => '\u{2026}',
        0x86 => '\u{2020}',
        0x87 => '\u{2021}',
        0x88 => '\u{02C6}',
        0x89 => '\u{2030}',
        0x8A => '\u{0160}',
        0x8B => '\u{2039}',
        0x8C => '\u{0152}',
        0x8E => '\u{017D}',
        0x91 => '\u{2018}',
        0x92 => '\u{2019}',
        0x93 => '\u{201C}',
        0x94 => '\u{201D}',
        0x95 => '\u{2022}',
        0x96 => '\u{2013}',
        0x97 => '\u{2014}',
        0x98 => '\u{02DC}',
        0x99 => '\u{2122}',
        0x9A => '\u{0161}',
        0x9B => '\u{203A}',
        0x9C => '\u{0153}',
        0x9E => '\u{017E}',
        0x9F => '\u{0178}',
        _ => return None,
    })
}

/// Text with its character references decoded, and for each of its bytes the source offset it
/// came from, the source's length last.
pub(crate) struct DecodedText {
    pub(crate) text: String,
    source_offsets: Vec<usize>,
}

impl DecodedText {
    pub(crate) fn new(source: &str) -> Self {
        let mut source_offsets = Vec::with_capacity(source.len() + 1);
        let text = decode(source, |start, len| {
            source_offsets.extend(std::iter::repeat_n(start, len));
        });
        source_offsets.push(source.len());
        Self {
            text,
            source_offsets,
        }
    }

    /// A decoded range over the whole references it came from.
    pub(crate) fn source_range(&self, range: &Range<usize>) -> Range<usize> {
        let source_end = self.source_offsets.last().copied().unwrap_or_default();
        let source_offset = |at: usize| self.source_offsets.get(at).copied().unwrap_or(source_end);
        source_offset(range.start)..source_offset(range.end)
    }
}

/// `source` with its character references decoded as a browser decodes an attribute's.
pub fn decoded_text(source: &str) -> String {
    decode(source, |_, _| {})
}

/// `on_decoded` hears, for each run of decoded bytes, the source offset they came from and
/// how many there are.
fn decode(source: &str, mut on_decoded: impl FnMut(usize, usize)) -> String {
    let bytes = source.as_bytes();
    let mut text = String::with_capacity(bytes.len());
    let mut reference_end = 0;
    for (index, character) in source.char_indices() {
        if index < reference_end {
            continue;
        }
        if character == '&'
            && let Some((decoded, end)) = reference(bytes, index)
        {
            text.push(decoded);
            on_decoded(index, decoded.len_utf8());
            reference_end = end;
        } else {
            text.push(character);
            for byte in index..index + character.len_utf8() {
                on_decoded(byte, 1);
            }
        }
    }
    text
}

/// The character an `&` at `start` stands for and where its reference ends: a known name, or a
/// decimal or hex number whose `;` HTML lets go.
fn reference(bytes: &[u8], start: usize) -> Option<(char, usize)> {
    let body = start + 1;
    if *bytes.get(body)? == b'#' {
        return number(bytes, body + 1);
    }
    // One past the longest name, as a longer run, a data URI's, can match none.
    let run = bytes
        .iter()
        .skip(body)
        .take(LONGEST_NAME + 1)
        .take_while(|byte| byte.is_ascii_alphanumeric())
        .count();
    if run == 0 || run > LONGEST_NAME {
        return None;
    }
    let end = body + run;
    let name = std::str::from_utf8(bytes.get(body..end)?).ok()?;
    let character = named(name)?;
    match bytes.get(end) {
        Some(b';') => Some((character, end + 1)),
        Some(b'=') => None,
        _ => is_legacy(name).then_some((character, end)),
    }
}

fn number(bytes: &[u8], start: usize) -> Option<(char, usize)> {
    let is_hex = matches!(bytes.get(start), Some(b'x' | b'X'));
    let first = if is_hex { start + 1 } else { start };
    let digits = bytes
        .get(first..)
        .unwrap_or_default()
        .iter()
        .take_while(|byte| {
            if is_hex {
                byte.is_ascii_hexdigit()
            } else {
                byte.is_ascii_digit()
            }
        })
        .count();
    if digits == 0 {
        return None;
    }
    let end = first + digits;
    let written = std::str::from_utf8(bytes.get(first..end)?).ok()?;
    let value = u32::from_str_radix(written, if is_hex { 16 } else { 10 }).ok();
    let end = if bytes.get(end) == Some(&b';') {
        end + 1
    } else {
        end
    };
    Some((character_for(value), end))
}

/// As HTML reads a number: zero, a surrogate or one past Unicode is U+FFFD.
fn character_for(value: Option<u32>) -> char {
    value
        .filter(|&value| value != 0)
        .and_then(|value| windows_1252(value).or_else(|| char::from_u32(value)))
        .unwrap_or(char::REPLACEMENT_CHARACTER)
}

#[cfg(test)]
mod tests {
    use super::{DecodedText, decoded_text};

    #[test]
    fn a_reference_decodes_to_its_character() {
        let cases = [
            ("alert(&quot;x&quot;)", "alert(\"x\")"),
            ("a &amp;&amp; b &lt;= c", "a && b <= c"),
            ("&QUOT;&#X22;&#034;&#x27;&apos;", "\"\"\"''"),
            ("&amp;quot;", "&quot;"),
            ("a?b=1&amp;c=2", "a?b=1&c=2"),
            ("a&b;c&amp;d", "a&b;c&d"),
            ("&;a&", "&;a&"),
            ("&nope; &#; & x", "&nope; &#; & x"),
            ("a &amp&amp b &lt c &quot", "a && b < c \""),
            ("&lt=b &ampx", "&lt=b &ampx"),
            ("&#0;&#xD800;&#x110000;", "\u{FFFD}\u{FFFD}\u{FFFD}"),
            ("&#150;&#128;&#x9F;", "\u{2013}\u{20AC}\u{0178}"),
            (
                "go&lpar;&rpar;&semi; a&colon;b &lcub;&rcub; &excl;&equals;",
                "go(); a:b {} !=",
            ),
        ];
        for (source, text) in cases {
            assert_eq!(DecodedText::new(source).text, text, "{source}");
            assert_eq!(decoded_text(source), text, "{source}");
        }
    }

    #[test]
    fn a_decoded_range_maps_back_over_whole_references() {
        let decoded = DecodedText::new("alert(&quot;x&quot;)");

        assert_eq!(decoded.source_range(&(6..9)), 6..19);
        assert_eq!(decoded.source_range(&(0..5)), 0..5);
        assert_eq!(decoded.source_range(&(9..10)), 19..20);
    }

    #[test]
    fn a_multi_byte_character_maps_each_of_its_bytes_to_its_reference() {
        let decoded = DecodedText::new("a&#x1F600;b");

        assert_eq!(decoded.text, "a😀b");
        assert_eq!(decoded.source_range(&(1..5)), 1..10);
    }
}
