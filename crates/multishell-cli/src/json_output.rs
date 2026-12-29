//! What the helper prints itself, indented and sorted as the app's own answers
//! are, so every command a script reads prints alike.

use multishell_core::shared::json::pretty_text;
use serde_json::Value;

use crate::outcome::{Failure, Outcome};
use crate::standard_output::print_line;

pub(crate) fn print_json(value: &Value) -> Outcome {
    let text = pretty_text(value).map_err(|error| Failure::Said(error.to_string()))?;
    print_line(&text)
}
