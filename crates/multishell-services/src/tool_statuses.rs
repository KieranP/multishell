//! What this machine's `gh` and `circleci` say of their version and login, for
//! the Integrations page: asked as it opens, never on the poll.

mod circleci;
mod github;

use std::path::Path;
use std::sync::Arc;

use multishell_core::model::settings::ServiceIntegration;
use multishell_daemon::LoginEnvironment;
use multishell_subprocess::bounded_run::BoundedEnd;
use multishell_subprocess::program_output::ProgramOutput;

use super::blocking_work::on_blocking_thread;
use super::repository_address::NEUTRAL_FOLDER;
use super::stand_in::STAND_IN_VERSION;
use super::tool_runner::{InstalledTool, READ_TIMEOUT, ToolProgram};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServiceToolStatus {
    NotInstalled,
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

/// How one service's tool is asked and how its answers read.
struct ServiceTool {
    integration: ServiceIntegration,
    version_arguments: &'static [&'static str],
    login_arguments: &'static [&'static str],
    status: fn(&str, &ToolAnswer) -> ServiceToolStatus,
}

const SERVICE_TOOLS: [ServiceTool; 2] = [github::TOOL, circleci::TOOL];

/// What each says while `debug services stand-in` answers for it.
pub(crate) fn stand_in_statuses() -> Vec<(ServiceIntegration, ServiceToolStatus)> {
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
pub(crate) async fn tool_statuses(
    environment: Arc<LoginEnvironment>,
) -> Vec<(ServiceIntegration, ServiceToolStatus)> {
    let [github, circleci] = &SERVICE_TOOLS;
    let (github, circleci) = tokio::join!(
        github.answer(environment.clone()),
        circleci.answer(environment)
    );
    vec![github, circleci]
}

impl ServiceTool {
    async fn answer(
        &self,
        environment: Arc<LoginEnvironment>,
    ) -> (ServiceIntegration, ServiceToolStatus) {
        let integration = self.integration;
        let found = on_blocking_thread(move || ToolProgram::find(integration, environment)).await;
        let status = match found {
            Ok(Some(program)) => self.ask(&InstalledTool::Program(program)).await,
            Ok(None) | Err(_) => ServiceToolStatus::NotInstalled,
        };
        (integration, status)
    }

    async fn ask(&self, tool: &InstalledTool) -> ServiceToolStatus {
        let version = answer_to(tool, self.version_arguments).await;
        let Some(version) = version.filter(|it| it.succeeded) else {
            return ServiceToolStatus::SaidNoVersion;
        };
        match answer_to(tool, self.login_arguments).await {
            Some(login) => (self.status)(&version.output, &login),
            None => ServiceToolStatus::SaidNothingOfALogin,
        }
    }
}

/// Asked where no repository is. `None` where it could not start or never ended.
async fn answer_to(tool: &InstalledTool, arguments: &[&str]) -> Option<ToolAnswer> {
    let runs_in = Path::new(NEUTRAL_FOLDER);
    match tool.run(arguments, runs_in, READ_TIMEOUT).await {
        Ok(BoundedEnd::Exited(output)) => Some(output.into()),
        Ok(BoundedEnd::TimedOut | BoundedEnd::Stopped) | Err(_) => None,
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

        let tools = tool_statuses(Arc::new(environment(bin.path()))).await;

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
    async fn a_tool_on_no_folder_of_the_path_is_not_installed() {
        let nothing = scratch_dir("service-tools-none");

        let mut environment = environment(nothing.path());
        let path = nothing.path().display().to_string();
        environment.variables.insert("PATH".to_owned(), path);

        let tools = tool_statuses(Arc::new(environment)).await;

        assert_eq!(
            tools,
            [
                (ServiceIntegration::GitHub, ServiceToolStatus::NotInstalled),
                (
                    ServiceIntegration::CircleCi,
                    ServiceToolStatus::NotInstalled
                ),
            ]
        );
    }
}
