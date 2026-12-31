//! JSON as the agents and their users write it, past what a strict parser takes or tells.

pub(super) mod comments;
pub(super) mod lone_surrogates;
pub(super) mod object_keys;

use serde_json::{Map, Value};

pub(super) fn text_field<'a>(object: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    object.get(key)?.as_str()
}

pub(super) fn object_of(value: Value) -> Option<Map<String, Value>> {
    match value {
        Value::Object(object) => Some(object),
        _ => None,
    }
}
