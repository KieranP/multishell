//! Node writes a lone surrogate escape where an agent cut text inside an
//! emoji, and a strict parser refuses the whole text over one.

const REPLACEMENT: &[u8] = "\u{FFFD}".as_bytes();
const ESCAPE_LENGTH: usize = 6;

/// JSON text with each `\uD800`-`\uDFFF` escape outside a high-then-low pair
/// turned into U+FFFD, which a strict parser takes.
pub(crate) fn with_lone_surrogate_escapes_replaced(bytes: &[u8]) -> Vec<u8> {
    let mut replaced = Vec::with_capacity(bytes.len());
    let mut rest = bytes;
    while let Some((&byte, after_byte)) = rest.split_first() {
        let Some((&escaped, after_escaped)) = after_byte.split_first().filter(|_| byte == b'\\')
        else {
            replaced.push(byte);
            rest = after_byte;
            continue;
        };
        let Some((escape, unit, after_escape)) = surrogate_escape(rest) else {
            replaced.extend([byte, escaped]);
            rest = after_escaped;
            continue;
        };
        let low = surrogate_escape(after_escape).filter(|(_, low, _)| *low >= 0xDC00);
        match low.filter(|_| unit < 0xDC00) {
            Some((low_escape, _, after_pair)) => {
                replaced.extend_from_slice(escape);
                replaced.extend_from_slice(low_escape);
                rest = after_pair;
            }
            None => {
                replaced.extend_from_slice(REPLACEMENT);
                rest = after_escape;
            }
        }
    }
    replaced
}

/// The `\uXXXX` escape `bytes` starts with, the UTF-16 unit it names and what follows it,
/// where that unit is a surrogate.
fn surrogate_escape(bytes: &[u8]) -> Option<(&[u8], u16, &[u8])> {
    let (escape, after) = bytes.split_at_checked(ESCAPE_LENGTH)?;
    let digits = escape.strip_prefix(b"\\u")?;
    if !digits.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let unit = u16::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()?;
    (0xD800..=0xDFFF)
        .contains(&unit)
        .then_some((escape, unit, after))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn replaced(text: &str) -> String {
        String::from_utf8(with_lone_surrogate_escapes_replaced(text.as_bytes())).unwrap()
    }

    #[test]
    fn a_lone_high_or_low_surrogate_becomes_the_replacement_character() {
        assert_eq!(replaced(r#""a\ud83d b""#), "\"a\u{FFFD} b\"");
        assert_eq!(replaced(r#""\uDE00""#), "\"\u{FFFD}\"");
        assert_eq!(replaced(r#""\ud83d""#), "\"\u{FFFD}\"");
    }

    #[test]
    fn a_whole_pair_and_other_escapes_are_left_as_written() {
        let text = "{\"a\": \"\\ud83d\\ude00 \\u00e9 \\\\ud83d \\n\"}";
        assert_eq!(replaced(text), text);
    }

    #[test]
    fn the_replaced_text_parses_where_the_original_did_not() {
        let text = r#"{"cut": "\ud83d", "kept": "x"}"#;
        assert!(serde_json::from_str::<serde_json::Value>(text).is_err());
        let value: serde_json::Value =
            serde_json::from_slice(&with_lone_surrogate_escapes_replaced(text.as_bytes())).unwrap();
        assert_eq!(value["cut"], "\u{FFFD}");
        assert_eq!(value["kept"], "x");
    }
}
