//! Node writes a lone surrogate escape where an agent cut text inside an
//! emoji, and a strict parser refuses the whole text over one.

const REPLACEMENT: &[u8] = "\u{FFFD}".as_bytes();
const ESCAPE_LENGTH: usize = 6;

/// JSON text with each `\uD800`-`\uDFFF` escape outside a high-then-low pair
/// turned into U+FFFD, which a strict parser takes.
pub(crate) fn with_lone_surrogate_escapes_replaced(bytes: &[u8]) -> Vec<u8> {
    let mut replaced = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'\\' || index + 1 >= bytes.len() {
            replaced.push(bytes[index]);
            index += 1;
            continue;
        }
        let Some(unit) = surrogate_escape(bytes, index) else {
            replaced.extend_from_slice(&bytes[index..index + 2]);
            index += 2;
            continue;
        };
        let pairs_with_low = unit < 0xDC00
            && surrogate_escape(bytes, index + ESCAPE_LENGTH).is_some_and(|low| low >= 0xDC00);
        if pairs_with_low {
            replaced.extend_from_slice(&bytes[index..index + 2 * ESCAPE_LENGTH]);
            index += 2 * ESCAPE_LENGTH;
        } else {
            replaced.extend_from_slice(REPLACEMENT);
            index += ESCAPE_LENGTH;
        }
    }
    replaced
}

/// The UTF-16 unit a `\uXXXX` escape at `start` names, where it is a surrogate.
fn surrogate_escape(bytes: &[u8], start: usize) -> Option<u16> {
    let escape = bytes.get(start..start + ESCAPE_LENGTH)?;
    if !escape.starts_with(b"\\u") || !escape[2..].iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let unit = u16::from_str_radix(std::str::from_utf8(&escape[2..]).ok()?, 16).ok()?;
    (0xD800..=0xDFFF).contains(&unit).then_some(unit)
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
