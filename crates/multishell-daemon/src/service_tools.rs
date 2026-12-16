//! What a host's `gh` and `circleci` say of their version and login, for the
//! Integrations page: asked as it opens, never on the poll.

mod circleci;
mod github;

use std::ffi::OsStr;
use std::path::Path;

use multishell_core::model::settings::ServiceIntegration;
use serde::{Deserialize, Serialize};

use crate::bounded_run::{BoundedEnd, OUTPUT_KEPT};
use crate::executable::find_executable;
use crate::login_environment::LoginEnvironment;
use crate::process::OutputTo;
use crate::services::{READ_TIMEOUT, STAND_IN_VERSION, ToolAnswer, run_tool};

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

/// What each says while `debug services stand-in` answers for it.
pub(crate) fn stood_in_for() -> Vec<(ServiceIntegration, ServiceToolStatus)> {
    let ready = |tool: &ServiceTool| {
        let status = ServiceToolStatus::Ready {
            version: STAND_IN_VERSION.to_owned(),
            account: None,
        };
        (tool.integration, status)
    };
    SERVICE_TOOLS.iter().map(ready).collect()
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
        let end = run_tool(
            executable,
            arguments,
            Path::new("/"),
            self.quiet,
            environment,
            READ_TIMEOUT,
            OutputTo::Memory(OUTPUT_KEPT),
        )
        .await;
        match end {
            Ok(BoundedEnd::Exited(output)) => Some(output.into()),
            Ok(BoundedEnd::TimedOut | BoundedEnd::Stopped) | Err(_) => None,
        }
    }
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
