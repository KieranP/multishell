//! `daemon`: this host's long-lived daemon, which the app reaches over ssh,
//! and the relay ssh runs to reach it. Docs/develop/rust-daemon/remote-hosts.md.

use multishell_daemon::{IDLE_EXIT, relay_standard_streams, serve_host};

use crate::command_options::CommandOptions;
use crate::usage_error::{Failure, Outcome};

pub(crate) const DAEMON: &str = "daemon";
const STDIO_FLAG: &str = "stdio";

pub(crate) fn run_daemon(arguments: &[String]) -> Outcome {
    let options = CommandOptions::parse(arguments, &[], &[STDIO_FLAG], DAEMON)?;
    let executable = std::env::current_exe()
        .map_err(|error| Failure::Said(format!("this program's own path: {error}")))?;
    let ran = if options.has(STDIO_FLAG) {
        relay_standard_streams(&executable)
    } else {
        serve_host(&executable, IDLE_EXIT)
    };
    ran.map(|()| 0)
        .map_err(|error| Failure::Said(error.to_string()))
}
