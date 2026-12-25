//! A page on a service's site as its own tool finds it, for the app to open.
//! See docs/develop/services.md.

use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::Arc;

use multishell_daemon::{LoginEnvironment, WantsGitHub};
use tempfile::TempDir;

use super::blocking;
use super::checkouts::{MachineFolder, Repositories};
use super::circleci::newest_run_on;
use super::installed_tools::ToolSource;
use super::readings::ServiceReadFailure;
use super::repository_address::{CircleCiAddress, GitHubAddress};
use super::tool_runner::{InstalledTool, ToolProgram};

#[derive(Clone, Debug, PartialEq, Eq)]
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

/// The address of `page` for a worktree of `project`; a stand-in has no page.
pub(super) async fn find_web_page(
    page: &ServiceWebPage,
    project: &Path,
    worktree: &MachineFolder,
    repositories: &Repositories,
    tools: ToolSource,
) -> Result<String, ServiceReadFailure> {
    let tools = tools.tools().await?;
    let runs_in = worktree.runs_tools_in();
    let said = match page {
        ServiceWebPage::CiRun { branch } => {
            let circleci = program(tools.circleci())?;
            let facts = repositories
                .of_worktree(worktree, project, WantsGitHub::No)
                .await?;
            let repository = CircleCiAddress::of(&facts, runs_in);
            open_newest_run(&circleci, &repository, branch).await?
        }
        ServiceWebPage::CiJob { id } => {
            let circleci = program(tools.circleci())?;
            opened_by_circleci(&circleci, &["job", "open", id], runs_in).await?
        }
        ServiceWebPage::NewPullRequest {
            head,
            head_owner,
            base,
        } => {
            let gh = program(tools.gh())?;
            let facts = repositories
                .of_worktree(worktree, project, WantsGitHub::Yes)
                .await?;
            let choosing = InstalledTool::Program(gh.clone());
            let repository = GitHubAddress::of(&facts, runs_in, &choosing).await;
            let head = match head_owner {
                Some(owner) => format!("{owner}:{head}"),
                None => head.clone(),
            };
            open_new_pull_request(&gh, &repository, &head, base).await?
        }
    };
    address_in(&String::from_utf8_lossy(&said)).ok_or(ServiceReadFailure::UnreadableAnswer)
}

/// Listed and then opened by its id: `run open` wants a checkout for a branch,
/// though told the project.
async fn open_newest_run(
    circleci: &ToolProgram,
    repository: &CircleCiAddress,
    branch: &str,
) -> Result<Vec<u8>, ServiceReadFailure> {
    let lister = InstalledTool::Program(circleci.clone());
    let newest = newest_run_on(&lister, repository, branch).await?;
    let run =
        newest.ok_or_else(|| ServiceReadFailure::Said(format!("No run found for {branch}")))?;
    opened_by_circleci(circleci, &["run", "open", &run.id], &repository.runs_in).await
}

async fn open_new_pull_request(
    gh: &ToolProgram,
    repository: &GitHubAddress,
    head: &str,
    base: &str,
) -> Result<Vec<u8>, ServiceReadFailure> {
    let asked = ["pr", "create", "--web", "--head", head, "--base", base];
    with_variable(gh, PRINTING_BROWSER)
        .read(&repository.gh_arguments(&asked)?, &repository.runs_in)
        .await
}

/// What `circleci` said and what it would have had a browser open.
async fn opened_by_circleci(
    circleci: &ToolProgram,
    asked: &[&str],
    runs_in: &Path,
) -> Result<Vec<u8>, ServiceReadFailure> {
    let printing = blocking(PrintingOpeners::new)
        .await?
        .map_err(|_| ServiceReadFailure::NotRun)?;
    printing.used_by(circleci).read(asked, runs_in).await
}

fn program(tool: Option<InstalledTool>) -> Result<ToolProgram, ServiceReadFailure> {
    match tool {
        Some(InstalledTool::Program(program)) => Ok(program),
        Some(InstalledTool::StandIn(_)) | None => Err(ServiceReadFailure::NotRun),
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

    use multishell_git::test_repository::{git_for_tests, git_in, repository};
    use multishell_test_support::scratch::write_script;

    use super::*;
    use crate::checkouts::tests::GitHere;

    /// Lists a run named for its branch and project, and opens one by its name.
    const OPENING_CIRCLECI: &str = r#"
case "$1 $2" in
  "run list") echo "[{\"id\":\"$7-of-$9\",\"branch\":\"$7\",\"revision\":\"abc1234\"}]" ;;
  "run open")
    echo "Opening the run"
    for opener in open xdg-open; do
      "$opener" "https://app.circleci.com/runs/$3?in=$(basename "$PWD")"
    done ;;
  *) exit 9 ;;
esac
"#;

    const OPENING_GH: &str = r#"
[ "$1 $2 $3 $4 $6 $8" = "pr create --web --head --base --repo" ] || exit 9
echo "Opening github.com/me/widgets in your browser." >&2
$GH_BROWSER "https://$9/compare/$7...$5?in=$(basename "$PWD")"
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
        let (scratch, folder) = repository();
        let origin = "https://github.com/me/widgets.git";
        git_in(&folder, &["remote", "add", "origin", origin]);
        if let Some(script) = script {
            write_script(script, &scratch.path().join(tool)).unwrap();
        }
        let environment = Arc::new(LoginEnvironment {
            shell: PathBuf::from("/bin/sh"),
            variables: HashMap::from([(
                "PATH".to_owned(),
                format!("{}:/usr/bin:/bin", scratch.path().display()),
            )]),
            fallback_reason: None,
        });
        let tools = ToolSource::LoginShell(environment.clone());
        let checkouts = GitHere::new(git_for_tests(), environment);
        let repositories = Repositories::new(Arc::new(checkouts));
        let worktree = MachineFolder { host: None, folder };
        find_web_page(&page, &worktree.folder, &worktree, &repositories, tools).await
    }

    #[tokio::test]
    async fn a_runs_page_is_the_branchs_newest_run_in_the_checkouts_project() {
        assert_eq!(
            page_of("feat", Some(OPENING_CIRCLECI)).await.as_deref(),
            Ok("https://app.circleci.com/runs/feat-of-gh/me/widgets?in=widgets")
        );
    }

    #[tokio::test]
    async fn a_branch_with_no_run_has_no_page() {
        assert_eq!(
            page_of("feat", Some("echo '[]'")).await,
            Err(ServiceReadFailure::Said("No run found for feat".to_owned()))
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
        let list = r#"[{"id":"r1","branch":"feat","revision":"abc1234"}]"#;
        let said_no_address = page_of("feat", Some(&format!("echo '{list}'"))).await;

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
