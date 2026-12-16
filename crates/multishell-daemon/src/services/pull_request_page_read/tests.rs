use std::sync::Arc;

use multishell_test_support::scratch::{scratch_dir, write_script};
use serde_json::{Value, json};
use tempfile::TempDir;

use super::*;
use crate::services::ServiceStandIn;
use crate::services::github::review_threads::tests::{page, thread};

const BOTH: PullRequestPageParts = PullRequestPageParts {
    checks: true,
    threads: true,
};

/// Each call a line of `calls`, its answer the file named for what it asks.
const SCRIPT: &str = r#"
here=${0%/*}
echo "$*" >> "$here/calls"
case "$*" in
  *--required*) answer=required;;
  "pr checks"*) answer=checks;;
  "pr view"*) answer=head;;
  *) answer=threads;;
esac
if [ -e "$here/$answer-fails" ]; then /bin/cat "$here/$answer-fails" >&2; exit 1; fi
/bin/cat "$here/$answer"
"#;

fn host() -> TempDir {
    let host = scratch_dir("page-read");
    write_script(SCRIPT, &host.path().join("gh")).unwrap();
    let build = json!({"name": "build", "workflow": "CI", "bucket": "fail", "link": ""});
    answer(&host, "checks", &json!([build]));
    answer(
        &host,
        "required",
        &json!([{"name": "build", "workflow": "CI"}]),
    );
    answer(&host, "head", &json!({"headRefOid": "def456"}));
    let threads = json!([thread("a.rs", &json!({}))]);
    answer(&host, "threads", &page(&threads, None));
    host
}

fn answer(host: &TempDir, name: &str, answer: &Value) {
    std::fs::write(host.path().join(name), answer.to_string()).unwrap();
}

fn calls(host: &TempDir) -> String {
    std::fs::read_to_string(host.path().join("calls")).unwrap_or_default()
}

fn stand_in() -> ServiceStandIn {
    let comments = json!([{"id": "c1", "author": "octocat", "body": "Guard it."}]);
    let stand_in = json!({"pullRequests": [{
        "number": 7, "title": "Seven", "state": "open", "headBranch": "feat",
        "headCommit": "abc123", "headRepository": "octocat/app",
        "checks": [{"name": "stood in", "status": "failed"}],
        "threads": [{"id": "t1", "path": "stood-in.rs", "comments": comments}],
    }]});
    ServiceStandIn::parse(&stand_in.to_string()).unwrap()
}

async fn read(host: &TempDir, parts: PullRequestPageParts) -> PullRequestPageReading {
    let tools = ToolSource::finding_only_those_in(host.path());
    let pull_request = &stand_in().pull_requests()[0];
    read_pull_request_page(host.path(), pull_request, parts, tools).await
}

fn names(reading: &PullRequestPageReading) -> (Option<Vec<&str>>, Option<Vec<&str>>) {
    let checks = reading.checks.as_ref().and_then(|it| it.checks.as_ref());
    let threads = reading.threads.as_ref().and_then(|it| it.threads.as_ref());
    (
        checks.map(|it| it.iter().map(|it| it.name.as_str()).collect()),
        threads.map(|it| it.iter().map(|it| it.path.as_str()).collect()),
    )
}

#[tokio::test]
async fn the_checks_are_of_the_head_there_now_and_not_the_one_last_listed() {
    let host = host();

    let reading = read(&host, BOTH).await;

    assert_eq!(names(&reading), (Some(vec!["build"]), Some(vec!["a.rs"])));
    let checks = reading.checks.unwrap();
    assert_eq!(checks.head_commit, "def456");
    assert!(checks.checks.unwrap()[0].is_required);
}

#[tokio::test]
async fn only_the_parts_asked_for_are_read() {
    let host = host();
    let threads_alone = PullRequestPageParts {
        checks: false,
        threads: true,
    };

    let reading = read(&host, threads_alone).await;

    assert_eq!(names(&reading), (None, Some(vec!["a.rs"])));
    assert_eq!(reading.checks, None);
    assert!(!calls(&host).contains("pr "), "{}", calls(&host));
}

#[tokio::test]
async fn one_part_that_fails_says_why_and_leaves_the_other() {
    let host = host();
    std::fs::write(host.path().join("head-fails"), "gh: gone away\n").unwrap();

    let reading = read(&host, BOTH).await;

    assert_eq!(names(&reading), (None, Some(vec!["a.rs"])));
    let checks = reading.checks.unwrap();
    let failure = ServiceReadFailure::Said("gh: gone away".to_owned());
    assert_eq!(checks.failure, Some(failure));
    assert_eq!(checks.head_commit, "abc123");
}

#[tokio::test]
async fn with_no_gh_both_parts_say_it_could_not_be_run() {
    let reading = read(&scratch_dir("page-read"), BOTH).await;

    let not_run = Some(ServiceReadFailure::NotRun);
    assert_eq!(reading.checks.unwrap().failure, not_run);
    assert_eq!(reading.threads.unwrap().failure, not_run);
}

#[tokio::test]
async fn a_stand_in_answers_both_parts_and_no_gh_hears_of_it() {
    let host = host();
    let pull_request = &stand_in().pull_requests()[0];
    let tools = ToolSource::StandIn(Arc::new(stand_in()));

    let reading = read_pull_request_page(host.path(), pull_request, BOTH, tools).await;

    let stood_in = (Some(vec!["stood in"]), Some(vec!["stood-in.rs"]));
    assert_eq!(names(&reading), stood_in);
    assert_eq!(reading.checks.unwrap().head_commit, "abc123");
    assert_eq!(calls(&host), "");
}
