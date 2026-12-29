//! Every key of every object in JSON text, in the order written, read without
//! parsing: a parse keeps only one of a key named twice.

use std::collections::HashSet;

/// One key as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ObjectKey {
    /// Which object the key is in, numbered by the order objects open.
    pub(crate) object: usize,
    /// The key once its escapes are decoded: two alike in one object are one
    /// key named twice.
    pub(crate) name: String,
}

pub(crate) fn object_keys(bytes: &[u8]) -> Vec<ObjectKey> {
    let mut keys = Vec::new();
    // One entry per open container: an object's number, `None` for an array.
    let mut containers: Vec<Option<usize>> = Vec::new();
    let mut objects_opened = 0;
    let mut expects_key = false;
    let mut index = 0;
    while let Some(byte) = bytes.get(index) {
        match byte {
            b'"' => {
                let start = index;
                index += 1;
                while let Some(inside) = bytes.get(index).filter(|it| **it != b'"') {
                    index += if *inside == b'\\' { 2 } else { 1 };
                }
                if expects_key && let Some(Some(object)) = containers.last() {
                    let end = (index + 1).min(bytes.len());
                    keys.push(ObjectKey {
                        object: *object,
                        name: decoded_key(bytes.get(start..end).unwrap_or_default()),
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
pub(crate) fn has_repeated_keys(text: &str) -> bool {
    let mut seen = HashSet::new();
    object_keys(text.as_bytes())
        .into_iter()
        .any(|key| !seen.insert((key.object, key.name)))
}

/// `quoted` runs from the opening quote to the closing one. A key left
/// unterminated stays as spelled; the parse after this refuses the text.
fn decoded_key(quoted: &[u8]) -> String {
    let after_opening = quoted.strip_prefix(b"\"").unwrap_or(quoted);
    let closed = after_opening.strip_suffix(b"\"");
    let spelled = closed.unwrap_or(after_opening);
    let spelled_text = String::from_utf8_lossy(spelled).into_owned();
    if closed.is_none() || !spelled.contains(&b'\\') {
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
