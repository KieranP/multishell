use multishell_daemon::RemoteRepository;
use multishell_test_support::scratch::{scratch_dir, write_script};
use tempfile::TempDir;

use super::*;
use crate::installed_tools::{InstalledTools, ToolSource};
use crate::tool_runner::InstalledTool;
use crate::{circleci, github};

/// Each call a line of `calls`: the folder it ran in, then its words in angle
/// brackets.
const LOG: &str = r#"
here=${0%/*}
printf '%s ' "$PWD" >> "$here/calls"
printf '<%s>' "$@" >> "$here/calls"
echo >> "$here/calls"
"#;

struct Host(TempDir);

impl Host {
    fn answering(script: &str) -> Host {
        let scratch = scratch_dir("repository-address");
        for tool in ["gh", "circleci"] {
            write_script(&format!("{LOG}{script}"), &scratch.path().join(tool)).unwrap();
        }
        Host(scratch)
    }

    async fn tools(&self) -> InstalledTools {
        let source = ToolSource::finding_only_those_in(self.0.path());
        source.tools().await.unwrap()
    }

    async fn gh(&self) -> InstalledTool {
        self.tools().await.gh().unwrap()
    }

    async fn circleci(&self) -> InstalledTool {
        self.tools().await.circleci().unwrap()
    }

    fn calls(&self) -> String {
        std::fs::read_to_string(self.0.path().join("calls")).unwrap_or_default()
    }
}

fn on_github(runs_in: &Path) -> GitHubAddress {
    GitHubAddress {
        repository: Ok(GitHubRepository {
            host: "github.example.com".to_owned(),
            repository: RemoteRepository {
                owner: "octocat".to_owned(),
                name: "app".to_owned(),
            },
        }),
        runs_in: runs_in.to_path_buf(),
    }
}

fn on_circleci(runs_in: &Path) -> CircleCiAddress {
    CircleCiAddress {
        slug: Ok("circleci/acme/widgets".to_owned()),
        runs_in: runs_in.to_path_buf(),
    }
}

/// The words of `call` up to the fields it asks for.
fn before_fields(call: &str) -> &str {
    call.split("<--json>").next().unwrap()
}

#[tokio::test]
async fn pull_requests_are_listed_by_name_where_no_repository_is() {
    let host = Host::answering("echo '[]'");
    let gh = host.gh().await;

    github::pull_requests(&gh, &on_github(Path::new(NEUTRAL_FOLDER)))
        .await
        .unwrap();
    github::pull_requests_headed_by(&gh, &on_github(Path::new(NEUTRAL_FOLDER)), "feat")
        .await
        .unwrap();

    let calls = host.calls();
    let calls: Vec<&str> = calls.lines().collect();
    assert_eq!(
        calls.iter().map(|it| before_fields(it)).collect::<Vec<_>>(),
        [
            "/ <pr><list><--state><all><--limit><100>",
            "/ <pr><list><--state><all><--head><feat><--limit><10>",
        ]
    );
    let named = "<--repo><github.example.com/octocat/app>";
    assert!(calls.iter().all(|it| it.ends_with(named)), "{calls:?}");
}

#[tokio::test]
async fn runs_are_listed_by_the_projects_slug_where_no_repository_is() {
    let host = Host::answering("echo '[]'");
    let circleci = host.circleci().await;

    let address = on_circleci(Path::new(NEUTRAL_FOLDER));
    circleci::recent_runs(&circleci, &address).await.unwrap();
    circleci::runs_on(&circleci, &address, "feat", 10)
        .await
        .unwrap();

    assert_eq!(
        host.calls(),
        "/ <run><list><--json><--limit><50><--project><circleci/acme/widgets>\n\
         / <run><list><--json><--limit><10><--branch><feat><--project><circleci/acme/widgets>\n"
    );
}

#[tokio::test]
async fn a_project_with_a_folder_here_has_its_tools_run_in_it_and_is_still_named() {
    let host = Host::answering("echo '[]'");
    let folder = host.0.path();

    github::pull_requests(&host.gh().await, &on_github(folder))
        .await
        .unwrap();
    circleci::recent_runs(&host.circleci().await, &on_circleci(folder))
        .await
        .unwrap();

    let start = format!("{} ", folder.display());
    let calls = host.calls();
    let calls: Vec<&str> = calls.lines().collect();
    assert_eq!(calls.len(), 2);
    assert!(calls.iter().all(|it| it.starts_with(&start)), "{calls:?}");
    assert!(calls[0].contains("<--repo>") && calls[1].contains("<--project>"));
}

#[tokio::test]
async fn a_service_with_no_name_for_the_repository_says_why_and_its_tool_does_not_run() {
    let host = Host::answering("echo '[]'");
    let unlinked = ServiceReadFailure::Said("unlinked".to_owned());
    let not_on_github = GitHubAddress {
        repository: Err(ServiceReadFailure::NotHosted),
        runs_in: PathBuf::from(NEUTRAL_FOLDER),
    };
    let not_on_circleci = CircleCiAddress {
        slug: Err(unlinked.clone()),
        runs_in: PathBuf::from(NEUTRAL_FOLDER),
    };

    let listed = github::pull_requests(&host.gh().await, &not_on_github).await;
    let ran = circleci::recent_runs(&host.circleci().await, &not_on_circleci).await;

    assert_eq!(listed.err(), Some(ServiceReadFailure::NotHosted));
    assert_eq!(ran.err(), Some(unlinked));
    assert_eq!(host.calls(), "");
}

#[tokio::test]
async fn circleci_is_told_by_both_its_names_to_look_for_no_update() {
    let script = r#"echo "\"$CIRCLECI_CLI_SKIP_UPDATE_CHECK $CIRCLE_NO_UPDATE_CHECK\"""#;
    let host = Host::answering(script);

    let circleci = host.circleci().await;
    let printed = circleci.read(&["version"], Path::new("/")).await.unwrap();

    assert_eq!(printed, b"\"true true\"\n");
}
