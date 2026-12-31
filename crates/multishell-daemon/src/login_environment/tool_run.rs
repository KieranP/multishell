//! Runs a program as the login shell would, with no repository but its folder's own.

use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::time::Duration;

use multishell_git::REPOSITORY_LOCATING_VARIABLES;
use multishell_subprocess::bounded_run::{BoundedEnd, run_bounded_to};
use multishell_subprocess::inherited_variables::inherited_variable_names;
use multishell_subprocess::launch::Launch;
use multishell_subprocess::program_output::OutputTo;
use tokio::sync::oneshot;

use super::LoginEnvironment;

/// One run of a tool, for `run_tool`.
pub struct ToolRun<'a, Argument> {
    pub executable: &'a Path,
    pub arguments: &'a [Argument],
    pub directory: &'a Path,
    /// The tool's own switches for no prompt, colour or update check.
    pub quiet: &'a [(&'a str, &'a str)],
    /// Variables of the login shell's that the tool must not see.
    pub unset: &'a [&'a str],
    pub bound: Duration,
    /// As `run_bounded_to`'s.
    pub stop: Option<oneshot::Receiver<()>>,
    pub output: OutputTo,
    /// As `Launch::recorded_name`.
    pub recorded_name: Option<String>,
}

pub async fn run_tool(
    run: ToolRun<'_, impl AsRef<OsStr>>,
    environment: &LoginEnvironment,
) -> io::Result<BoundedEnd> {
    let mut variables = environment.variables_in(run.directory, run.quiet);
    variables.retain(|(name, _)| {
        !run.unset.contains(&name.as_str())
            && !REPOSITORY_LOCATING_VARIABLES.contains(&name.as_str())
    });
    let daemon_variables = inherited_variable_names(|_| true);
    let removed: Vec<&str> = daemon_variables.iter().map(String::as_str).collect();
    let launch = Launch {
        environment: &variables,
        removed: &removed,
        recorded_name: run.recorded_name,
        ..Launch::new(run.executable, run.arguments, run.directory)
    };
    run_bounded_to(&launch, run.bound, run.stop, run.output).await
}
