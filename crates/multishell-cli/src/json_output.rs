//! What the helper prints itself, indented and sorted as the app's own answers
//! are, so every command a script reads prints alike.

use multishell_daemon::control::pretty_json;
use serde_json::Value;

use crate::standard_output::print_line;
use crate::usage_error::Failure;

pub(crate) fn print_json(value: &Value) -> Result<(), Failure> {
    let text = pretty_json(value).map_err(|error| Failure::Said(error.to_string()))?;
    print_line(&text)
}
