//! A tool's answer that is a JSON list.

use multishell_core::shared::decoding::lossy_elements;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::readings::ServiceReadFailure;

/// A record missing what is needed of it costs itself alone; output that is not
/// a JSON array fails the read.
pub(super) fn listed_records<Record: DeserializeOwned>(
    json: &[u8],
) -> Result<Vec<Record>, ServiceReadFailure> {
    let answer: Vec<Value> =
        serde_json::from_slice(json).map_err(|_| ServiceReadFailure::UnreadableAnswer)?;
    Ok(lossy_elements(Value::Array(answer)))
}
