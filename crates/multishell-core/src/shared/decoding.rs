//! The decode verbs of Docs/design/state-and-store.md, as serde attributes.
//! A field's verb says what a wrong type costs:
//!
//! - strict, `#[serde(default)]`: absent reads as the default, a wrong type
//!   fails the file, which is what moves it aside rather than saving an
//!   empty workspace over it;
//! - tolerant, `#[serde(default, deserialize_with = "tolerant")]`: absent or
//!   unreadable reads as the default, for what this build may not understand;
//! - lossy, `#[serde(default, deserialize_with = "lossy")]`: a collection whose
//!   bad elements are dropped one by one, and which is empty where it is not
//!   an array at all.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// The value, or its default where it does not read as `T`.
pub fn tolerant<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Default,
{
    let value = Value::deserialize(deserializer)?;
    Ok(T::deserialize(value).unwrap_or_default())
}

/// Every element that reads as `T`, the rest dropped.
pub fn lossy<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    Ok(lossy_elements(Value::deserialize(deserializer)?))
}

/// What `lossy` keeps of a value already read.
pub fn lossy_elements<T: DeserializeOwned>(value: Value) -> Vec<T> {
    match value {
        Value::Array(items) => items
            .into_iter()
            .filter_map(|item| T::deserialize(item).ok())
            .collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Deserialize, Debug, Default, PartialEq)]
    #[serde(rename_all = "camelCase")]
    struct Sample {
        #[serde(default)]
        strict_path: String,
        #[serde(default, deserialize_with = "tolerant")]
        tolerant_order: Option<u8>,
        #[serde(default, deserialize_with = "lossy")]
        items: Vec<u8>,
    }

    fn read(json: &str) -> serde_json::Result<Sample> {
        serde_json::from_str(json)
    }

    #[test]
    fn the_strict_read_defaults_what_is_absent_and_fails_on_what_is_wrong() {
        assert_eq!(read("{}").unwrap().strict_path, "");
        assert_eq!(
            read(r#"{"strictPath": "/bin/fish"}"#).unwrap().strict_path,
            "/bin/fish"
        );
        assert!(read(r#"{"strictPath": 7}"#).is_err());
    }

    #[test]
    fn the_tolerant_read_keeps_the_rest_of_the_file() {
        let sample = read(r#"{"tolerantOrder": "x", "strictPath": "/bin/fish"}"#).unwrap();
        assert_eq!(sample.tolerant_order, None);
        assert_eq!(sample.strict_path, "/bin/fish");
        assert_eq!(
            read(r#"{"tolerantOrder": 3}"#).unwrap().tolerant_order,
            Some(3)
        );
    }

    #[test]
    fn bad_elements_of_every_shape_are_skipped() {
        let sample = read(r#"{"items": [7, "text", null, [1, 2], {}, 300, 9]}"#).unwrap();
        assert_eq!(sample.items, [7, 9]);
    }

    #[test]
    fn a_collection_that_is_not_an_array_reads_as_empty() {
        assert!(read(r#"{"items": {"oops": 1}}"#).unwrap().items.is_empty());
        assert!(read(r#"{"items": 3}"#).unwrap().items.is_empty());
    }

    #[test]
    fn an_integer_past_the_signed_range_is_written_back_as_read() {
        let value: Value = serde_json::from_str("12345678901234567890").unwrap();
        assert_eq!(value.to_string(), "12345678901234567890");
    }
}
