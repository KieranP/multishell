//! A number in a settings file, kept as the user spelled it: a string
//! carrying the literal behind a marker across the parse; see agents/hook-files.md.

use std::sync::LazyLock;

/// U+0001 and a token this process alone knows, so a string of the user's
/// cannot be taken for a marked number on the way back out.
static MARK: LazyLock<String> = LazyLock::new(|| {
    let token = uuid::Uuid::new_v4().simple().to_string();
    format!("\\u0001{token:.8}")
});

const NUMBER_CHARACTERS: &str = "0123456789+-.eE";

pub(super) fn marking(json: &str) -> String {
    let mut marked = String::with_capacity(json.len() + 32);
    let mut rest = json;
    let mut is_in_string = false;
    let mut is_escaped = false;
    while let Some(character) = rest.chars().next() {
        if !is_in_string && (character == '-' || character.is_ascii_digit()) {
            let (run, after) = rest.split_at(
                rest.find(|it| !NUMBER_CHARACTERS.contains(it))
                    .unwrap_or(rest.len()),
            );
            // Only a literal JSON allows; anything else stays for the parser to refuse.
            if is_json_number(run.as_bytes()) {
                marked.push('"');
                marked.push_str(&MARK);
                marked.push_str(run);
                marked.push('"');
            } else {
                marked.push_str(run);
            }
            rest = after;
            continue;
        }
        marked.push(character);
        rest = rest.strip_prefix(character).unwrap_or_default();
        if !is_in_string {
            is_in_string = character == '"';
        } else if is_escaped {
            is_escaped = false;
        } else if character == '\\' {
            is_escaped = true;
        } else if character == '"' {
            is_in_string = false;
        }
    }
    marked
}

/// `-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?`, RFC 8259's grammar.
fn is_json_number(run: &[u8]) -> bool {
    let mut index = 0;
    let digits = |index: &mut usize| {
        let start = *index;
        while run.get(*index).is_some_and(u8::is_ascii_digit) {
            *index += 1;
        }
        *index - start
    };
    if run.first() == Some(&b'-') {
        index += 1;
    }
    match run.get(index) {
        None => return false,
        Some(b'0') => index += 1,
        Some(_) if digits(&mut index) == 0 => return false,
        Some(_) => {}
    }
    if run.get(index) == Some(&b'.') {
        index += 1;
        if digits(&mut index) == 0 {
            return false;
        }
    }
    if matches!(run.get(index), Some(b'e' | b'E')) {
        index += 1;
        if matches!(run.get(index), Some(b'+' | b'-')) {
            index += 1;
        }
        if digits(&mut index) == 0 {
            return false;
        }
    }
    index == run.len()
}

/// Each marked string back to the bare literal it carries.
pub(super) fn unmarking(rendered: &str) -> String {
    let opening = format!("\"{}", *MARK);
    let mut out = String::with_capacity(rendered.len());
    let mut rest = rendered;
    while let Some((before, after)) = rest.split_once(&opening) {
        out.push_str(before);
        let (literal, ending) = after.split_at(
            after
                .find(|it| !NUMBER_CHARACTERS.contains(it))
                .unwrap_or(after.len()),
        );
        if !literal.is_empty()
            && let Some(after_quote) = ending.strip_prefix('"')
        {
            out.push_str(literal);
            rest = after_quote;
        } else {
            out.push_str(&opening);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_literal_comes_back_as_it_went_in_and_a_string_is_left_alone() {
        let text =
            r#"{"a": 1.0, "b": [-0.1, 1e-7, 12345678901234567890123], "s": "1.0", "t": "x\"2"}"#;
        let marked = marking(text);
        assert!(!marked.contains(": 1.0,"));
        let value: serde_json::Value = serde_json::from_str(&marked).unwrap();
        let rendered = serde_json::to_string(&value).unwrap();
        assert_eq!(
            unmarking(&rendered),
            r#"{"a":1.0,"b":[-0.1,1e-7,12345678901234567890123],"s":"1.0","t":"x\"2"}"#
        );
    }

    #[test]
    fn only_rfc_8259s_numbers_are_marked() {
        for number in ["0", "-0", "10", "1.5", "1e5", "1E+5", "-2.5e-3"] {
            assert!(is_json_number(number.as_bytes()), "{number}");
        }
        for not_number in ["01", "1-2", "-", "1e", "1.e5", "1.", "-01", "1e+"] {
            assert!(!is_json_number(not_number.as_bytes()), "{not_number}");
        }
    }
}
