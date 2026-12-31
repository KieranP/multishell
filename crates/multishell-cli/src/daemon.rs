//! `daemon`: this host's long-lived daemon, which the app reaches over ssh,
//! and the relay ssh runs to reach it. docs/develop/daemon/remote-hosts.md.

use multishell_core::shared::system_words::system_words;
use multishell_daemon::{IDLE_EXIT, STDIO_FLAG, relay_standard_streams, serve_host};

use crate::command_options::CommandOptions;
use crate::outcome::{Failure, Outcome};

pub(crate) fn run_daemon(arguments: &[String]) -> Outcome {
    let options = CommandOptions::parse(arguments, &[], &[STDIO_FLAG])?;
    let executable = std::env::current_exe().map_err(|error| {
        Failure::Said(format!("this program's own path: {}", system_words(&error)))
    })?;
    let ran = if options.has(STDIO_FLAG) {
        relay_standard_streams(&executable)
    } else {
        serve_host(&executable, IDLE_EXIT)
    };
    ran.map_err(|error| Failure::Said(error.to_string()))
}
