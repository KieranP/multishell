//! What a host's `gh` and `circleci` say of their version and login, for the
//! Integrations page: asked as it opens, never on the poll.

mod circleci;
mod github;

use std::ffi::OsStr;
use std::path::Path;
use std::time::Duration;

use multishell_core::model::settings::ServiceIntegration;
use serde::{Deserialize, Serialize};

use crate::bounded_run::{BoundedEnd, run_bounded};
use crate::executable::find_executable;
use crate::git::REPOSITORY_LOCATING_VARIABLES;
use crate::login_environment::{LoginEnvironment, daemon_variable_names};
use crate::process::{Launch, ProgramOutput};

/// Each login check is a network call; one hung on a dead connection must end.
const TOOL_TIMEOUT: Duration = Duration::from_secs(30);
/// `gh` would read that repository for every project, as git would its own.
const GITHUB_REPOSITORY_VARIABLE: &str = "GH_REPO";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceToolStatus {
    NotInstalled,
    /// Installed, but nothing is read without git, which finds the repository.
    NeedsGit,
    LoggedOut,
    Ready {
        version: String,
        account: Option<String>,
    },
    /// Older than the commands this build runs.
    TooOld {
        version: String,
        minimum: String,
    },
    SaidNoVersion,
    SaidNothingOfALogin,
    /// It answered in a way this build cannot read, said as it said it.
    Unreadable {
        said: String,
    },
}

/// How one service's tool is asked and how its answers read.
struct ServiceTool {
    integration: ServiceIntegration,
    version_arguments: &'static [&'static str],
    login_arguments: &'static [&'static str],
    /// The tool's own switches for no prompt, colour or update check.
    quiet: &'static [(&'static str, &'static str)],
    status: fn(&str, &ToolAnswer) -> ServiceToolStatus,
}

const SERVICE_TOOLS: [ServiceTool; 2] = [github::TOOL, circleci::TOOL];

/// What a tool printed, and whether it exited 0.
#[derive(Clone, Debug, Default)]
struct ToolAnswer {
    output: String,
    error: String,
    succeeded: bool,
}

impl ToolAnswer {
    fn everything_said(&self) -> String {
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

/// Every tool asked at once, as each waits on its own service.
pub(crate) async fn service_tools(
    environment: &LoginEnvironment,
    has_git: bool,
) -> Vec<(ServiceIntegration, ServiceToolStatus)> {
    let [github, circleci] = &SERVICE_TOOLS;
    let (github, circleci) = tokio::join!(
        github.answer(environment, has_git),
        circleci.answer(environment, has_git)
    );
    vec![github, circleci]
}

impl ServiceTool {
    async fn answer(
        &self,
        environment: &LoginEnvironment,
        has_git: bool,
    ) -> (ServiceIntegration, ServiceToolStatus) {
        let executable = environment
            .path()
            .and_then(|path| find_executable(self.integration.executable_name(), OsStr::new(path)));
        let status = match executable {
            None => ServiceToolStatus::NotInstalled,
            Some(_) if !has_git => ServiceToolStatus::NeedsGit,
            Some(executable) => self.ask(&executable, environment).await,
        };
        (self.integration, status)
    }

    async fn ask(&self, executable: &Path, environment: &LoginEnvironment) -> ServiceToolStatus {
        let version = self
            .run(executable, self.version_arguments, environment)
            .await;
        let Some(version) = version.filter(|it| it.succeeded) else {
            return ServiceToolStatus::SaidNoVersion;
        };
        match self
            .run(executable, self.login_arguments, environment)
            .await
        {
            Some(login) => (self.status)(&version.output, &login),
            None => ServiceToolStatus::SaidNothingOfALogin,
        }
    }

    /// Asked where no repository is. `None` where it could not start or never ended.
    async fn run(
        &self,
        executable: &Path,
        arguments: &[&str],
        environment: &LoginEnvironment,
    ) -> Option<ToolAnswer> {
        let nowhere = Path::new("/");
        let mut variables = environment.variables_in(nowhere, self.quiet);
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
            directory: nowhere,
            environment: &variables,
            removed: &removed,
        };
        match run_bounded(&launch, TOOL_TIMEOUT, None).await {
            Ok(BoundedEnd::Exited(output)) => Some(output.into()),
            Ok(BoundedEnd::TimedOut | BoundedEnd::Stopped) | Err(_) => None,
        }
    }
}

fn first_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use multishell_test_support::scratch::{scratch_dir, write_script};

    use super::*;

    fn environment(bin: &Path) -> LoginEnvironment {
        LoginEnvironment {
            shell: PathBuf::from("/bin/sh"),
            variables: HashMap::from([
                (
                    "PATH".to_owned(),
                    format!("{}:/usr/bin:/bin", bin.display()),
                ),
                ("GH_REPO".to_owned(), "someone/else".to_owned()),
            ]),
            fallback_reason: None,
        }
    }

    const ANSWERING_GH: &str = r#"
case "$1" in
  --version) echo "gh version 2.103.2 (2026-10-23)" ;;
  auth) echo "Logged in to github.com account ${GH_REPO:-octocat}$GH_PROMPT_DISABLED (keyring)" ;;
esac
"#;

    #[tokio::test]
    async fn each_tool_is_asked_its_version_and_login_quietly_and_without_a_set_repository() {
        let bin = scratch_dir("service-tools");
        write_script(ANSWERING_GH, &bin.path().join("gh")).unwrap();
        write_script("exit 3", &bin.path().join("circleci")).unwrap();

        let tools = service_tools(&environment(bin.path()), true).await;

        assert_eq!(
            tools,
            [
                (
                    ServiceIntegration::GitHub,
                    ServiceToolStatus::Ready {
                        version: "2.103.2".to_owned(),
                        account: Some("octocat1".to_owned()),
                    }
                ),
                (
                    ServiceIntegration::CircleCi,
                    ServiceToolStatus::SaidNoVersion
                ),
            ]
        );
    }

    #[tokio::test]
    async fn a_tool_is_not_run_where_there_is_no_git_to_find_the_repository() {
        let bin = scratch_dir("service-tools-no-git");
        let ran = bin.path().join("ran");
        write_script(
            &format!("touch '{}'", ran.display()),
            &bin.path().join("gh"),
        )
        .unwrap();
        let mut environment = environment(bin.path());
        environment
            .variables
            .insert("PATH".to_owned(), bin.path().display().to_string());

        let tools = service_tools(&environment, false).await;

        let statuses: Vec<ServiceToolStatus> = tools.into_iter().map(|it| it.1).collect();
        assert_eq!(
            statuses,
            [ServiceToolStatus::NeedsGit, ServiceToolStatus::NotInstalled]
        );
        assert!(!ran.exists());
    }
}
