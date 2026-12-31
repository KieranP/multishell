//! Reads JSON a person may have edited by hand: of a key written twice the first
//! stands, a whole number may be written `60.0`, and a comma may follow the last entry.

use std::fmt;

use serde::de::{DeserializeOwned, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::{Error, Map, Value};

use super::{LARGEST_EXACT_INTEGER, read_deep};
use crate::shared::text::bytes_without_byte_order_mark;

/// 2^63, the first double past an `i64`.
const INTEGERS_END: f64 = 9_223_372_036_854_775_808.0;

pub fn read_hand_edited<T: DeserializeOwned>(bytes: &[u8]) -> serde_json::Result<T> {
    let text = bytes_without_byte_order_mark(bytes);
    match read_value(text) {
        Err(failure) if failure.is_syntax() => read_value(&without_trailing_commas(text)),
        read => read,
    }
}

fn read_value<T: DeserializeOwned>(text: &[u8]) -> serde_json::Result<T> {
    let HandEdited(value) = read_deep(text)?;
    T::deserialize(&value).or_else(|failure| {
        T::deserialize(with_whole_numbers(value)).map_err(|_| with_its_line::<T>(failure, text))
    })
}

/// A comma after an array's or object's last entry blanked out, so a failure keeps its place.
fn without_trailing_commas(text: &[u8]) -> Vec<u8> {
    let mut kept = text.to_vec();
    let (mut is_in_string, mut is_escaped) = (false, false);
    let (mut last, mut comma_after_entry) = (None, None);
    for (index, &byte) in text.iter().enumerate() {
        if is_in_string {
            is_in_string = is_escaped || byte != b'"';
            is_escaped = !is_escaped && byte == b'\\';
            continue;
        }
        match byte {
            _ if byte.is_ascii_whitespace() => continue,
            b',' if !matches!(last, None | Some(b',' | b'[' | b'{' | b':')) => {
                comma_after_entry = Some(index);
            }
            b']' | b'}' => {
                if let Some(comma) = comma_after_entry.take().and_then(|it| kept.get_mut(it)) {
                    *comma = b' ';
                }
            }
            _ => comma_after_entry = None,
        }
        is_in_string = byte == b'"';
        last = Some(byte);
    }
    kept
}

/// `-0` and `1e16` as integers too, for a field that takes nothing else.
fn with_whole_numbers(value: Value) -> Value {
    match value {
        Value::Number(number) => match number.as_f64().filter(|_| number.is_f64()) {
            Some(double) if double.fract() == 0.0 && double.abs() < INTEGERS_END => {
                Value::from(double as i64)
            }
            _ => Value::Number(number),
        },
        Value::Array(items) => items.into_iter().map(with_whole_numbers).collect(),
        Value::Object(entries) => entries
            .into_iter()
            .map(|(key, value)| (key, with_whole_numbers(value)))
            .collect(),
        other => other,
    }
}

/// A failure in a value already read names no line, so the text is read again
/// for the same failure with one.
fn with_its_line<T: DeserializeOwned>(failure: Error, text: &[u8]) -> Error {
    match serde_json::from_slice::<T>(text) {
        Err(placed) if placed.to_string().starts_with(&failure.to_string()) => placed,
        _ => failure,
    }
}

struct HandEdited(Value);

impl<'de> Deserialize<'de> for HandEdited {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(ValueVisitor).map(HandEdited)
    }
}

struct ValueVisitor;

impl<'de> Visitor<'de> for ValueVisitor {
    type Value = Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("any JSON value")
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_bool<E>(self, value: bool) -> Result<Value, E> {
        Ok(Value::from(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
        Ok(Value::from(value))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Value, E> {
        Ok(Value::from(value))
    }

    fn visit_f64<E>(self, value: f64) -> Result<Value, E> {
        Ok(whole_number(value).map_or_else(|| Value::from(value), Value::from))
    }

    fn visit_str<E>(self, value: &str) -> Result<Value, E> {
        Ok(Value::from(value))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Value, A::Error> {
        let mut array = Vec::new();
        while let Some(HandEdited(item)) = items.next_element()? {
            array.push(item);
        }
        Ok(Value::Array(array))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Value, A::Error> {
        let mut object = Map::new();
        while let Some((key, HandEdited(value))) = entries.next_entry::<String, _>()? {
            object.entry(key).or_insert(value);
        }
        Ok(Value::Object(object))
    }
}

/// Such a double reads as itself again where a field takes one, and one spelled
/// otherwise than an integer, as `1e+17` and `-0`, stays a double to be written so.
fn whole_number(value: f64) -> Option<i64> {
    let is_negative_zero = value == 0.0 && value.is_sign_negative();
    let is_whole = value.fract() == 0.0 && value.abs() <= LARGEST_EXACT_INTEGER;
    (is_whole && !is_negative_zero).then_some(value as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::json::pretty_text;

    #[test]
    fn one_comma_before_a_closing_bracket_is_passed_over_and_two_or_a_lone_one_are_not() {
        let read = |text: &str| read_hand_edited::<Value>(text.as_bytes());
        let expected = serde_json::json!({ "a": [1, 2], "b": ",}" });
        assert_eq!(read(r#"{ "a": [1, 2,], "b": ",}", }"#).unwrap(), expected);

        for refused in ["[1,,]", "[,]", "{,}", "[1,", "{\"a\":,}"] {
            assert!(read(refused).is_err(), "{refused}");
        }
        let failure = read("{\n  \"a\": [1,],\n  \"b\": x\n}").unwrap_err();
        assert_eq!(failure.line(), 3);
    }

    #[test]
    fn a_number_is_written_back_as_our_own_files_spell_it() {
        for (read, written) in [("60.0", "60"), ("1e+17", "1e+17"), ("-0.0", "-0")] {
            let value: Value = read_hand_edited(read.as_bytes()).unwrap();
            assert_eq!(pretty_text(&value).unwrap(), written);
        }
    }
}
