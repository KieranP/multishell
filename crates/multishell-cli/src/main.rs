//! The `multishell` command: drives its own build's app, and reports a pane's
//! state for the shell integration and hooks. docs/develop/helper.md.
#![cfg_attr(
    test,
    allow(
        clippy::let_underscore_must_use,
        clippy::string_slice,
        reason = "a panic is how a test fails, and what it leaves behind goes with its folder"
    )
)]

mod agent_hooks;
mod arguments;
mod command_options;
mod commands;
mod control;
mod daemon;
mod helper;
mod json_output;
mod outcome;
mod relay;
mod reports;
mod standard_output;
#[cfg(test)]
mod test_support;
mod usage;
mod worktree_option;

use std::collections::HashMap;
use std::process::ExitCode;

/// The process's variables, read once, so each command takes them as data.
type Environment = HashMap<String, String>;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    let environment: Environment = std::env::vars_os()
        .map(|(key, value)| {
            (
                key.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            )
        })
        .collect();
    helper::run(&arguments, &environment)
}
