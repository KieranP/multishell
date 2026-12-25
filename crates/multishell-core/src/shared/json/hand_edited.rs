//! Reads JSON a person may have edited by hand: of a key written twice the first
//! stands, and a whole number may be written `60.0`.

use std::fmt;

use serde::de::{DeserializeOwned, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::{Error, Map, Value};

use super::LARGEST_EXACT_INTEGER;
use crate::shared::text::bytes_without_byte_order_mark;

/// 2^63, the first double past an `i64`.
const INTEGERS_END: f64 = 9_223_372_036_854_775_808.0;

pub(crate) fn read_hand_edited<T: DeserializeOwned>(bytes: &[u8]) -> serde_json::Result<T> {
    let text = bytes_without_byte_order_mark(bytes);
    let HandEdited(value) = serde_json::from_slice(text)?;
    T::deserialize(&value).or_else(|failure| {
        T::deserialize(with_whole_numbers(value)).map_err(|_| with_its_line::<T>(failure, text))
    })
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
    fn a_number_is_written_back_as_our_own_files_spell_it() {
        for (read, written) in [("60.0", "60"), ("1e+17", "1e+17"), ("-0.0", "-0")] {
            let value: Value = read_hand_edited(read.as_bytes()).unwrap();
            assert_eq!(pretty_text(&value).unwrap(), written);
        }
    }
}
