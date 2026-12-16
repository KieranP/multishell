//! The `multishell` command: drives its own build's app, and reports a pane's
//! state for the shell integration and hooks. Docs/develop/rust-helper.md.

mod agent_hooks;
mod arguments;
mod command_options;
mod commands;
mod control;
mod daemon;
mod helper;
mod json_output;
mod relay;
mod reports;
mod standard_output;
mod usage;
mod usage_error;
mod worktree_option;

use std::collections::HashMap;

/// The process's variables, read once, so each command takes them as data.
type Environment = HashMap<String, String>;

fn main() {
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
    std::process::exit(helper::run(&arguments, &environment));
}
