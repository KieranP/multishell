//! Every key of every object in JSON text, in the order written, read without
//! parsing: a parse keeps only one of a key named twice.

use std::collections::HashSet;
use std::ops::Range;

/// One key as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectKey {
    /// Which object the key is in, numbered by the order objects open.
    pub object: usize,
    /// The key once its escapes are decoded: two alike in one object are one
    /// key named twice.
    pub name: String,
    /// Where the quoted key sits, quotes included.
    pub byte_range: Range<usize>,
}

pub fn object_keys(bytes: &[u8]) -> Vec<ObjectKey> {
    let mut keys = Vec::new();
    // One entry per open container: an object's number, `None` for an array.
    let mut containers: Vec<Option<usize>> = Vec::new();
    let mut objects_opened = 0;
    let mut expects_key = false;
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'"' => {
                let start = index;
                index += 1;
                while index < bytes.len() && bytes[index] != b'"' {
                    index += if bytes[index] == b'\\' { 2 } else { 1 };
                }
                if expects_key && let Some(Some(object)) = containers.last() {
                    let end = (index + 1).min(bytes.len());
                    keys.push(ObjectKey {
                        object: *object,
                        name: decoded_key(&bytes[start..end]),
                        byte_range: start..end,
                    });
                    expects_key = false;
                }
            }
            b'{' => {
                containers.push(Some(objects_opened));
                objects_opened += 1;
                expects_key = true;
            }
            b'[' => {
                containers.push(None);
                expects_key = false;
            }
            b'}' | b']' => {
                containers.pop();
                expects_key = false;
            }
            b',' => expects_key = matches!(containers.last(), Some(Some(_))),
            _ => {}
        }
        index += 1;
    }
    keys
}

/// Whether any object names a key twice, compared once escapes are decoded.
pub fn has_repeated_keys(text: &str) -> bool {
    let mut seen = HashSet::new();
    object_keys(text.as_bytes())
        .into_iter()
        .any(|key| !seen.insert((key.object, key.name)))
}

/// `quoted` runs from the opening quote to the closing one. A key left
/// unterminated stays as spelled; the parse after this refuses the text.
fn decoded_key(quoted: &[u8]) -> String {
    let is_closed = quoted.len() > 1 && quoted.last() == Some(&b'"');
    let spelled = &quoted[1..quoted.len() - usize::from(is_closed)];
    let spelled_text = String::from_utf8_lossy(spelled).into_owned();
    if !is_closed || !spelled.contains(&b'\\') {
        return spelled_text;
    }
    serde_json::from_slice(quoted).unwrap_or(spelled_text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str) -> Vec<(usize, String)> {
        object_keys(text.as_bytes())
            .into_iter()
            .map(|key| (key.object, key.name))
            .collect()
    }

    #[test]
    fn keys_are_listed_in_the_order_written_with_the_object_they_sit_in() {
        assert_eq!(
            names(r#"{"a": {"x": [1, {"y": "v"}]}, "b": ["s", "t"]}"#),
            [
                (0, "a".to_owned()),
                (1, "x".to_owned()),
                (2, "y".to_owned()),
                (0, "b".to_owned())
            ]
        );
    }

    #[test]
    fn a_key_spelled_with_an_escape_is_named_as_decoded() {
        assert_eq!(
            names("{\"mod\\u0065l\": 1, \"q\\\"t\": 2}"),
            [(0, "model".to_owned()), (0, "q\"t".to_owned())]
        );
    }

    #[test]
    fn the_range_covers_the_quoted_key() {
        let text = r#"{"ab": 1}"#;
        let key = &object_keys(text.as_bytes())[0];
        assert_eq!(&text[key.byte_range.clone()], "\"ab\"");
    }

    #[test]
    fn a_repeat_counts_within_one_object_only() {
        assert!(has_repeated_keys(r#"{"a": 1, "b": "x,\"y", "a": 2}"#));
        assert!(has_repeated_keys(
            "{\"model\": \"opus\", \"mod\\u0065l\": \"sonnet\"}"
        ));
        assert!(!has_repeated_keys(
            r#"{"a": {"type": "x"}, "b": [{"type": "y"}, {"type": "z"}]}"#
        ));
    }

    #[test]
    fn an_unterminated_key_is_named_as_spelled() {
        assert_eq!(names(r#"{"ab"#), [(0, "ab".to_owned())]);
    }
}
