//! Runs a service's command-line tool, or answers for it, and reads its end.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use multishell_core::model::settings::ServiceIntegration;
use multishell_daemon::{LoginEnvironment, ToolRun, run_tool};
use multishell_subprocess::bounded_run::{BoundedEnd, OUTPUT_KEPT};
use multishell_subprocess::program_exit::ProgramExit;
use multishell_subprocess::program_output::{OutputTo, ProgramOutput};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use super::readings::ServiceReadFailure;
use super::stand_in::ServiceStandIn;
use super::tool_command_name::tool_command_name;
use super::{circleci, github};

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

/// A service's tool as found on the login shell's PATH.
#[derive(Clone)]
pub(super) struct ToolProgram {
    pub(super) executable: PathBuf,
    pub(super) environment: Arc<LoginEnvironment>,
    pub(super) quiet: &'static [(&'static str, &'static str)],
    /// What its words say of why a call failed.
    pub(super) failure_in: fn(&str) -> ServiceReadFailure,
}

impl ToolProgram {
    /// Blocks on a stat for each folder of the PATH.
    pub(super) fn find(
        integration: ServiceIntegration,
        environment: Arc<LoginEnvironment>,
    ) -> Option<ToolProgram> {
        let executable = environment.find(integration.executable_name())?;
        Some(match integration {
            ServiceIntegration::GitHub => ToolProgram {
                executable,
                environment,
                quiet: github::QUIET_VARIABLES,
                failure_in: github::failure_in,
            },
            ServiceIntegration::CircleCi => ToolProgram {
                executable,
                environment,
                quiet: circleci::QUIET_VARIABLES,
                failure_in: circleci::failure_in,
            },
        })
    }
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

    /// What it runs with, a stand-in with nothing.
    pub(super) fn environment(&self) -> Option<&LoginEnvironment> {
        match self {
            InstalledTool::Program(program) => Some(&program.environment),
            InstalledTool::StandIn(_) => None,
        }
    }

    /// What it printed where it exited 0.
    pub(super) async fn read(
        &self,
        arguments: &[impl AsRef<OsStr>],
        runs_in: &Path,
    ) -> Result<Vec<u8>, ServiceReadFailure> {
        self.read_to(arguments, runs_in, OutputTo::Memory(OUTPUT_KEPT))
            .await
    }

    /// As `read`, for an answer longer than `read` keeps.
    pub(super) async fn read_to(
        &self,
        arguments: &[impl AsRef<OsStr>],
        runs_in: &Path,
        output: OutputTo,
    ) -> Result<Vec<u8>, ServiceReadFailure> {
        let end = self.run_to(arguments, runs_in, READ_TIMEOUT, output).await;
        self.answer_of(end, |it| it.succeeded().then(|| it.standard_output.clone()))
    }

    /// What `answer_in` finds in what it printed, for a tool whose exit is part
    /// of its answer.
    pub(super) async fn read_where(
        &self,
        arguments: &[impl AsRef<OsStr>],
        runs_in: &Path,
        answer_in: impl Fn(&ProgramOutput) -> Option<Vec<u8>>,
    ) -> Result<Vec<u8>, ServiceReadFailure> {
        let end = self.run(arguments, runs_in, READ_TIMEOUT).await;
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
        runs_in: &Path,
        bound: Duration,
    ) -> io::Result<BoundedEnd> {
        let output = OutputTo::Memory(OUTPUT_KEPT);
        self.run_to(arguments, runs_in, bound, output).await
    }

    async fn run_to(
        &self,
        arguments: &[impl AsRef<OsStr>],
        runs_in: &Path,
        bound: Duration,
        output: OutputTo,
    ) -> io::Result<BoundedEnd> {
        match self {
            InstalledTool::Program(program) => {
                let run = ToolRun {
                    executable: &program.executable,
                    arguments,
                    directory: runs_in,
                    quiet: program.quiet,
                    unset: &[GITHUB_REPOSITORY_VARIABLE],
                    bound,
                    output,
                    recorded_name: tool_command_name(&program.executable, arguments),
                };
                run_tool(run, &program.environment).await
            }
            InstalledTool::StandIn(stand_in) => stand_in.answer_circleci(arguments),
        }
    }

    fn failure_of(&self, output: &ProgramOutput) -> ServiceReadFailure {
        match (output.said(), &output.exit) {
            (Some(said), _) => match self {
                InstalledTool::Program(program) => (program.failure_in)(&said),
                InstalledTool::StandIn(_) => ServiceReadFailure::Said(first_line(&said)),
            },
            (None, ProgramExit::Code(code)) => ServiceReadFailure::Exited(*code),
            (None, ProgramExit::Signal(signal)) => ServiceReadFailure::EndedBySignal(*signal),
        }
    }
}

pub(super) const BRANCH_LOOKUP_WIDTH: usize = 4;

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

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use multishell_subprocess::run_recording::RunRecording;
    use multishell_test_support::scratch::{scratch_dir, write_script};

    use super::*;

    fn gh_running(script: &str, folder: &Path) -> InstalledTool {
        let gh = folder.join("gh");
        write_script(script, &gh).unwrap();
        InstalledTool::Program(ToolProgram {
            executable: gh,
            environment: Arc::new(LoginEnvironment::finding_no_tool()),
            quiet: &[],
            failure_in: github::failure_in,
        })
    }

    #[tokio::test]
    async fn a_silent_tool_ended_by_a_signal_is_not_said_to_have_exited() {
        let scratch = scratch_dir("signalled-tool");
        let killed = gh_running("kill -9 $$", scratch.path());
        let answer = killed.read(&["pr", "list"], scratch.path()).await;
        assert_eq!(answer, Err(ServiceReadFailure::EndedBySignal(9)));

        let exited = gh_running("exit 9", scratch.path());
        let answer = exited.read(&["pr", "list"], scratch.path()).await;
        assert_eq!(answer, Err(ServiceReadFailure::Exited(9)));
    }

    #[tokio::test]
    async fn a_tool_that_fails_with_words_on_its_output_alone_is_quoted() {
        let scratch = scratch_dir("talking-tool");
        let failing = gh_running("echo 'no such run'; exit 1", scratch.path());

        let answer = failing.read(&["run", "view"], scratch.path()).await;

        let said = "no such run".to_owned();
        assert_eq!(answer, Err(ServiceReadFailure::Said(said)));
    }

    #[tokio::test]
    async fn a_run_of_a_service_tool_is_recorded_under_its_first_words() {
        let scratch = scratch_dir("recorded-tool");
        let tool = gh_running("exit 0", scratch.path());
        let recording = RunRecording::start();

        let answer = tool.read(&["pr", "list", "--head", "mine"], scratch.path());
        assert_eq!(answer.await.unwrap(), b"");

        let folder = scratch.path().to_string_lossy();
        let runs = recording.take().finished;
        let named: Vec<&str> = runs
            .iter()
            .filter(|run| run.directory == folder)
            .map(|run| run.command.as_str())
            .collect();
        assert_eq!(named, ["gh pr list"]);
    }

    #[tokio::test]
    async fn each_tool_has_the_login_shells_token_not_its_repository_and_gh_no_forced_colour() {
        let scratch = scratch_dir("tool-environment");
        for tool in ["gh", "circleci"] {
            write_script("/usr/bin/env", &scratch.path().join(tool)).unwrap();
        }
        let login = [
            ("PATH", scratch.path().to_str().unwrap()),
            ("GH_TOKEN", "a-token"),
            ("CIRCLECI_CLI_TOKEN", "a-token"),
            ("GIT_DIR", "/elsewhere/.git"),
            ("GIT_WORK_TREE", "/elsewhere"),
            ("GH_REPO", "someone/else"),
            ("CLICOLOR_FORCE", "1"),
        ];
        let environment = Arc::new(LoginEnvironment {
            shell: PathBuf::from("/bin/sh"),
            variables: HashMap::from(
                login.map(|(name, value)| (name.to_owned(), value.to_owned())),
            ),
            fallback_reason: None,
        });

        for (integration, token) in [
            (ServiceIntegration::GitHub, "GH_TOKEN=a-token"),
            (ServiceIntegration::CircleCi, "CIRCLECI_CLI_TOKEN=a-token"),
        ] {
            let program = ToolProgram::find(integration, environment.clone()).unwrap();
            let tool = InstalledTool::Program(program);

            let printed = tool.read(&["read"], scratch.path()).await.unwrap();

            let printed = String::from_utf8(printed).unwrap();
            assert!(printed.lines().any(|line| line == token), "{printed}");
            for kept_out in ["GIT_DIR=", "GIT_WORK_TREE=", "GH_REPO="] {
                assert!(!printed.contains(kept_out), "{integration:?}: {printed}");
            }
            assert_eq!(
                printed.contains("CLICOLOR_FORCE=0"),
                integration == ServiceIntegration::GitHub
            );
        }
    }
}
