//! The JSON records the helper prints, whose fields without a value are left out.

use serde_json::{Map, Value};

/// Of an object, the fields that have a value, its own and not those of one inside it.
pub(crate) fn without_missing(record: Value) -> Value {
    match record {
        Value::Object(fields) => fields
            .into_iter()
            .filter(|(_, value)| !value.is_null())
            .collect::<Map<String, Value>>()
            .into(),
        other => other,
    }
}

/// `record` with the fields of `added` that have a value.
pub(crate) fn with_fields(mut record: Value, added: Value) -> Value {
    if let (Value::Object(fields), Value::Object(added)) = (&mut record, without_missing(added)) {
        fields.extend(added);
    }
    record
}
