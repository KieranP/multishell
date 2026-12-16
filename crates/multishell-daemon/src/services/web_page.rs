//! A page on a service's site as its own tool finds it, for the app to open on
//! the desktop, which need not be this host. See Docs/develop/rust-services.md.

use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tempfile::TempDir;

use super::blocking;
use super::installed_tools::{InstalledTools, ToolSource};
use super::readings::ServiceReadFailure;
use super::tool_runner::{InstalledTool, ToolProgram};
use crate::login_environment::LoginEnvironment;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceWebPage {
    /// The newest CI run of `branch`, by its name on the remote.
    CiRun { branch: String },
    /// One job of a CI run, by its service's id for it.
    CiJob { id: String },
    /// GitHub's page for a new pull request of `head`, by its name on the
    /// remote, into `base`.
    NewPullRequest {
        head: String,
        /// `None` where the remote's URL names no repository.
        head_owner: Option<String>,
        base: String,
    },
}

/// What `circleci` looks for on the PATH to open a browser, on macOS then Linux.
const BROWSER_OPENERS: [&str; 5] = [
    "open",
    "xdg-open",
    "x-www-browser",
    "www-browser",
    "wslview",
];
/// `gh` runs this with the address in place of a browser, its output its own.
const PRINTING_BROWSER: (&str, &str) = ("GH_BROWSER", "echo");
const PRINT_ADDRESS_SCRIPT: &str = "#!/bin/sh\nprintf '%s\\n' \"$1\"\n";
const ADDRESS_STARTS: [&str; 2] = ["https://", "http://"];

/// The address of `page` for the checkout at `folder`; a stand-in has no page.
pub(crate) async fn find_web_page(
    page: &ServiceWebPage,
    folder: &Path,
    tools: ToolSource,
) -> Result<String, ServiceReadFailure> {
    let tools = tools.tools().await?;
    let said = match page {
        ServiceWebPage::CiRun { branch } => {
            opened_by_circleci(&tools, &["run", "open", "--branch", branch], folder).await?
        }
        ServiceWebPage::CiJob { id } => {
            opened_by_circleci(&tools, &["job", "open", id], folder).await?
        }
        ServiceWebPage::NewPullRequest {
            head,
            head_owner,
            base,
        } => {
            let gh = tools.gh().ok_or(ServiceReadFailure::NotRun)?;
            let head = match head_owner {
                Some(owner) => format!("{owner}:{head}"),
                None => head.clone(),
            };
            let asked = ["pr", "create", "--web", "--head", &head, "--base", base];
            with_variable(&program(gh)?, PRINTING_BROWSER)
                .read(&asked, folder)
                .await?
        }
    };
    address_in(&String::from_utf8_lossy(&said)).ok_or(ServiceReadFailure::UnreadableAnswer)
}

/// What `circleci` said and what it would have had a browser open.
async fn opened_by_circleci(
    tools: &InstalledTools,
    asked: &[&str],
    folder: &Path,
) -> Result<Vec<u8>, ServiceReadFailure> {
    let circleci = program(tools.circleci().ok_or(ServiceReadFailure::NotRun)?)?;
    let printing = blocking(PrintingOpeners::new)
        .await?
        .map_err(|_| ServiceReadFailure::NotRun)?;
    printing.used_by(&circleci).read(asked, folder).await
}

fn program(tool: InstalledTool) -> Result<ToolProgram, ServiceReadFailure> {
    match tool {
        InstalledTool::Program(program) => Ok(program),
        InstalledTool::StandIn(_) => Err(ServiceReadFailure::NotRun),
    }
}

fn with_variable(tool: &ToolProgram, (name, value): (&str, &str)) -> InstalledTool {
    let mut environment = LoginEnvironment::clone(&tool.environment);
    environment
        .variables
        .insert(name.to_owned(), value.to_owned());
    InstalledTool::Program(ToolProgram {
        environment: Arc::new(environment),
        ..tool.clone()
    })
}

fn address_in(said: &str) -> Option<String> {
    said.split_whitespace()
        .find(|word| ADDRESS_STARTS.iter().any(|start| word.starts_with(start)))
        .map(str::to_owned)
}

/// Stand-ins for the programs that open a browser, which print the address
/// they are given: `circleci` has no flag for printing it.
struct PrintingOpeners(TempDir);

impl PrintingOpeners {
    fn new() -> io::Result<PrintingOpeners> {
        let folder = tempfile::tempdir()?;
        for name in BROWSER_OPENERS {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o700)
                .open(folder.path().join(name))?;
            io::Write::write_all(&mut file, PRINT_ADDRESS_SCRIPT.as_bytes())?;
        }
        Ok(PrintingOpeners(folder))
    }

    /// `tool` finding these before the programs they stand in for.
    fn used_by(&self, tool: &ToolProgram) -> InstalledTool {
        let own = tool.environment.path().unwrap_or_default();
        let path = format!("{}:{own}", self.0.path().display());
        with_variable(tool, ("PATH", &path))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use multishell_test_support::scratch::{scratch_dir, write_script};

    use super::*;

    const OPENING_CIRCLECI: &str = r#"
[ "$1 $2 $3" = "run open --branch" ] || exit 9
echo "Opening the latest run"
for opener in open xdg-open; do
  "$opener" "https://app.circleci.com/runs/$4?in=$(basename "$PWD")"
done
"#;

    const OPENING_GH: &str = r#"
[ "$1 $2 $3 $4 $6" = "pr create --web --head --base" ] || exit 9
echo "Opening github.com/me/widgets in your browser." >&2
$GH_BROWSER "https://github.com/me/widgets/compare/$7...$5?in=$(basename "$PWD")"
"#;

    async fn page_of(branch: &str, circleci: Option<&str>) -> Result<String, ServiceReadFailure> {
        let page = ServiceWebPage::CiRun {
            branch: branch.to_owned(),
        };
        found_by("circleci", circleci, page).await
    }

    async fn new_pull_request_page(
        head_owner: Option<&str>,
        gh: Option<&str>,
    ) -> Result<String, ServiceReadFailure> {
        let page = ServiceWebPage::NewPullRequest {
            head: "kp/feat".to_owned(),
            head_owner: head_owner.map(str::to_owned),
            base: "main".to_owned(),
        };
        found_by("gh", gh, page).await
    }

    /// With `script` for the service's `tool`, or none installed.
    async fn found_by(
        tool: &str,
        script: Option<&str>,
        page: ServiceWebPage,
    ) -> Result<String, ServiceReadFailure> {
        let scratch = scratch_dir("service-web-page");
        let folder = scratch.path().join("widgets");
        std::fs::create_dir(&folder).unwrap();
        if let Some(script) = script {
            write_script(script, &scratch.path().join(tool)).unwrap();
        }
        let environment = LoginEnvironment {
            shell: PathBuf::from("/bin/sh"),
            variables: HashMap::from([(
                "PATH".to_owned(),
                format!("{}:/usr/bin:/bin", scratch.path().display()),
            )]),
            fallback_reason: None,
        };
        let tools = ToolSource::LoginShell(Arc::new(environment));
        find_web_page(&page, &folder, tools).await
    }

    #[tokio::test]
    async fn a_runs_page_is_what_circleci_would_have_opened_for_the_branch_in_that_folder() {
        assert_eq!(
            page_of("kp/feat", Some(OPENING_CIRCLECI)).await.as_deref(),
            Ok("https://app.circleci.com/runs/kp/feat?in=widgets")
        );
    }

    #[tokio::test]
    async fn a_jobs_page_is_what_circleci_would_have_opened_for_its_id() {
        let opening = r#"
[ "$1 $2" = "job open" ] || exit 9
open "https://app.circleci.com/jobs/$3"
"#;
        let page = ServiceWebPage::CiJob {
            id: "j1".to_owned(),
        };
        assert_eq!(
            found_by("circleci", Some(opening), page).await.as_deref(),
            Ok("https://app.circleci.com/jobs/j1")
        );
    }

    #[tokio::test]
    async fn a_page_not_found_says_why() {
        let refused = page_of("feat", Some("echo 'No runs on feat' >&2; exit 1")).await;
        let said_no_address = page_of("feat", Some("echo Opened")).await;

        assert_eq!(
            refused,
            Err(ServiceReadFailure::Said("No runs on feat".to_owned()))
        );
        assert_eq!(said_no_address, Err(ServiceReadFailure::UnreadableAnswer));
        assert_eq!(page_of("feat", None).await, Err(ServiceReadFailure::NotRun));
    }

    #[tokio::test]
    async fn a_new_pull_requests_page_is_what_gh_would_have_opened_for_the_owners_branch() {
        assert_eq!(
            new_pull_request_page(Some("me"), Some(OPENING_GH))
                .await
                .as_deref(),
            Ok("https://github.com/me/widgets/compare/main...me:kp/feat?in=widgets")
        );
        assert_eq!(
            new_pull_request_page(None, Some(OPENING_GH))
                .await
                .as_deref(),
            Ok("https://github.com/me/widgets/compare/main...kp/feat?in=widgets")
        );
    }

    #[tokio::test]
    async fn a_new_pull_requests_page_gh_did_not_give_says_why() {
        let refused = new_pull_request_page(None, Some("echo 'no such base' >&2; exit 1")).await;

        assert_eq!(
            refused,
            Err(ServiceReadFailure::Said("no such base".to_owned()))
        );
        assert_eq!(
            new_pull_request_page(None, None).await,
            Err(ServiceReadFailure::NotRun)
        );
    }
}
