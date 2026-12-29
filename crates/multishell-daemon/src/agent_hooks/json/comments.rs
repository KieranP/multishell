//! JSON with comments, as Gemini reads its files and a user may write them.

/// `//` and `/* */` comments stripped outside strings, where a URL's `//` is
/// text. A block comment leaves a space, so `1/**/2` stays two tokens.
pub(crate) fn without_comments(text: &str) -> String {
    let mut stripped = String::with_capacity(text.len());
    let mut characters = text.chars().peekable();
    let mut in_string = false;
    while let Some(character) = characters.next() {
        if in_string {
            stripped.push(character);
            if character == '\\' {
                if let Some(escaped) = characters.next() {
                    stripped.push(escaped);
                }
            } else if character == '"' {
                in_string = false;
            }
        } else if character == '/' && characters.peek() == Some(&'/') {
            while characters
                .next_if(|it| *it != '\n' && *it != '\r')
                .is_some()
            {}
        } else if character == '/' && characters.peek() == Some(&'*') {
            characters.next();
            let mut previous = None;
            for skipped in characters.by_ref() {
                if previous == Some('*') && skipped == '/' {
                    break;
                }
                previous = Some(skipped);
            }
            stripped.push(' ');
        } else {
            in_string = character == '"';
            stripped.push(character);
        }
    }
    stripped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_comment_ends_at_its_line_whatever_the_line_ending() {
        assert_eq!(
            without_comments("{\n  // steering\n  \"a\": 1\n}\n"),
            "{\n  \n  \"a\": 1\n}\n"
        );
        assert_eq!(
            without_comments("{\r\n  // steering\r\n  \"a\": 1\r\n}\r\n"),
            "{\r\n  \r\n  \"a\": 1\r\n}\r\n"
        );
    }

    #[test]
    fn a_urls_slashes_in_a_string_are_text() {
        assert_eq!(
            without_comments(r#"{"url": "https://example.com"} // note"#),
            r#"{"url": "https://example.com"} "#
        );
    }

    #[test]
    fn a_block_comment_still_separates_the_tokens_beside_it() {
        assert_eq!(without_comments(r#"{"a": 1/**/2}"#), r#"{"a": 1 2}"#);
    }

    #[test]
    fn a_block_comment_spanning_lines_inside_an_array_goes() {
        assert_eq!(
            without_comments("{\"a\": [1, /* one\n two */ 2]}"),
            "{\"a\": [1,   2]}"
        );
    }

    #[test]
    fn comment_marks_inside_a_string_are_text() {
        let text = r#"{"a": "say \"// hi\" /* no */"}"#;
        assert_eq!(without_comments(text), text);
    }

    #[test]
    fn a_string_starting_with_a_combining_mark_is_still_a_string() {
        assert_eq!(
            without_comments("{\"a\": \"\u{0301}see https://x\", \"b\": 1} // note"),
            "{\"a\": \"\u{0301}see https://x\", \"b\": 1} "
        );
    }
}
