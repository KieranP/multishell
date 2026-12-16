//! Runs a service's command-line tool as the login shell would, quietly and
//! with no repository but the folder's own.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use super::readings::ServiceReadFailure;
use super::stand_in::ServiceStandIn;
use crate::bounded_run::{BoundedEnd, OUTPUT_KEPT, run_bounded_to};
use crate::git::REPOSITORY_LOCATING_VARIABLES;
use crate::login_environment::{LoginEnvironment, daemon_variable_names};
use crate::process::{Launch, OutputTo, ProgramOutput};
use crate::protocol::SessionExit;

/// Each read is a network call; one hung on a dead connection must end.
pub(crate) const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// `gh` would read that repository for every project, as git would its own.
const GITHUB_REPOSITORY_VARIABLE: &str = "GH_REPO";

/// What a tool printed, and whether it exited 0.
#[derive(Clone, Debug, Default)]
pub(crate) struct ToolAnswer {
    pub(crate) output: String,
    pub(crate) error: String,
    pub(crate) succeeded: bool,
}

impl ToolAnswer {
    pub(crate) fn everything_said(&self) -> String {
        format!("{}\n{}", self.output, self.error)
    }
}

impl From<ProgramOutput> for ToolAnswer {
    fn from(output: ProgramOutput) -> ToolAnswer {
        ToolAnswer {
            succeeded: output.succeeded(),
            output: String::from_utf8_lossy(&output.standard_output).into_owned(),
            error: String::from_utf8_lossy(&output.standard_error).into_owned(),
        }
    }
}

/// `quiet` holds the tool's own switches for no prompt, colour or update check.
pub(crate) async fn run_tool(
    executable: &Path,
    arguments: &[impl AsRef<OsStr>],
    directory: &Path,
    quiet: &[(&str, &str)],
    environment: &LoginEnvironment,
    bound: Duration,
    output: OutputTo,
) -> io::Result<BoundedEnd> {
    let mut variables = environment.variables_in(directory, quiet);
    variables.retain(|(name, _)| {
        name != GITHUB_REPOSITORY_VARIABLE
            && !REPOSITORY_LOCATING_VARIABLES.contains(&name.as_str())
    });
    let daemon_variables = daemon_variable_names();
    let removed: Vec<&str> = daemon_variables.iter().map(String::as_str).collect();
    let launch = Launch {
        program: executable,
        argument_zero: executable.as_os_str().to_owned(),
        arguments,
        directory,
        environment: &variables,
        removed: &removed,
    };
    run_bounded_to(&launch, bound, None, output).await
}

/// A service's tool as found on the login shell's PATH.
#[derive(Clone)]
pub(super) struct ToolProgram {
    pub(super) executable: PathBuf,
    pub(super) environment: Arc<LoginEnvironment>,
    pub(super) quiet: &'static [(&'static str, &'static str)],
    /// What its words say of why a call failed.
    pub(super) failure_in: fn(&str) -> ServiceReadFailure,
}

/// A service's tool, or what `debug services stand-in` answers for it. Every
/// call goes through `run_to`, so a tool stood in for never starts.
#[derive(Clone)]
pub(super) enum InstalledTool {
    Program(ToolProgram),
    StandIn(Arc<ServiceStandIn>),
}

impl InstalledTool {
    pub(super) fn stand_in(&self) -> Option<&ServiceStandIn> {
        match self {
            InstalledTool::Program(_) => None,
            InstalledTool::StandIn(stand_in) => Some(stand_in),
        }
    }

    /// What it printed where it exited 0.
    pub(super) async fn read(
        &self,
        arguments: &[&str],
        directory: &Path,
    ) -> Result<Vec<u8>, ServiceReadFailure> {
        self.read_to(arguments, directory, OutputTo::Memory(OUTPUT_KEPT))
            .await
    }

    /// As `read`, for an answer longer than `read` keeps.
    pub(super) async fn read_to(
        &self,
        arguments: &[&str],
        directory: &Path,
        output: OutputTo,
    ) -> Result<Vec<u8>, ServiceReadFailure> {
        let end = self
            .run_to(arguments, directory, READ_TIMEOUT, output)
            .await;
        self.answer_of(end, |it| it.succeeded().then(|| it.standard_output.clone()))
    }

    /// What `answer_in` finds in what it printed, for a tool whose exit is part
    /// of its answer.
    pub(super) async fn read_where(
        &self,
        arguments: &[&str],
        directory: &Path,
        answer_in: impl Fn(&ProgramOutput) -> Option<Vec<u8>>,
    ) -> Result<Vec<u8>, ServiceReadFailure> {
        let end = self.run(arguments, directory, READ_TIMEOUT).await;
        self.answer_of(end, answer_in)
    }

    fn answer_of(
        &self,
        end: io::Result<BoundedEnd>,
        answer_in: impl Fn(&ProgramOutput) -> Option<Vec<u8>>,
    ) -> Result<Vec<u8>, ServiceReadFailure> {
        match end {
            Ok(BoundedEnd::Exited(output)) => {
                answer_in(&output).ok_or_else(|| self.failure_of(&output))
            }
            Ok(BoundedEnd::TimedOut | BoundedEnd::Stopped) => Err(ServiceReadFailure::TimedOut),
            Err(_) => Err(ServiceReadFailure::NotRun),
        }
    }

    pub(super) async fn run(
        &self,
        arguments: &[impl AsRef<OsStr>],
        directory: &Path,
        bound: Duration,
    ) -> io::Result<BoundedEnd> {
        let output = OutputTo::Memory(OUTPUT_KEPT);
        self.run_to(arguments, directory, bound, output).await
    }

    async fn run_to(
        &self,
        arguments: &[impl AsRef<OsStr>],
        directory: &Path,
        bound: Duration,
        output: OutputTo,
    ) -> io::Result<BoundedEnd> {
        match self {
            InstalledTool::Program(program) => {
                run_tool(
                    &program.executable,
                    arguments,
                    directory,
                    program.quiet,
                    &program.environment,
                    bound,
                    output,
                )
                .await
            }
            InstalledTool::StandIn(stand_in) => stand_in.answer_circleci(arguments),
        }
    }

    fn failure_of(&self, output: &ProgramOutput) -> ServiceReadFailure {
        let said = [&output.standard_error, &output.standard_output]
            .into_iter()
            .map(|stream| String::from_utf8_lossy(stream).trim().to_owned())
            .find(|text| !text.is_empty());
        match (said, &output.exit) {
            (Some(said), _) => match self {
                InstalledTool::Program(program) => (program.failure_in)(&said),
                InstalledTool::StandIn(_) => ServiceReadFailure::Said(first_line(&said)),
            },
            (None, SessionExit::Code(code)) => ServiceReadFailure::Exited(*code),
            (None, SessionExit::Signal(signal)) => ServiceReadFailure::Exited(*signal),
        }
    }
}

/// Each item asked about, `width` at a time, answered in no order.
pub(super) async fn ask_each<Item, Answer, Asking>(
    items: impl IntoIterator<Item = Item>,
    width: usize,
    ask: impl Fn(Item) -> Asking,
) -> Vec<Answer>
where
    Asking: Future<Output = Answer> + Send + 'static,
    Answer: Send + 'static,
{
    let slots = Arc::new(Semaphore::new(width));
    let mut asks = JoinSet::new();
    for item in items {
        let (asking, slots) = (ask(item), slots.clone());
        asks.spawn(async move {
            let _slot = slots.acquire_owned().await;
            asking.await
        });
    }
    let mut answers = Vec::new();
    while let Some(joined) = asks.join_next().await {
        answers.extend(joined.ok());
    }
    answers
}

pub(crate) fn first_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .to_owned()
}
