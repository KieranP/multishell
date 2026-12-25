use std::fmt::Write;
use std::sync::Arc;

use multishell_subprocess::bounded_run::OUTPUT_KEPT;
use multishell_test_support::scratch::{scratch_dir, write_script};
use serde_json::json;
use tempfile::TempDir;

use super::*;
use crate::{CiRunStatus, ServiceStandIn};

const PAGE: &str = "https://github.com/octocat/app/pull/7";

/// Each call's words in angle brackets, a line each in one write as calls
/// overlap, then the job's own answer.
const SCRIPT: &str = r#"
here=${0%/*}
call=$(printf '<%s>' "$@")
echo "$call" >> "$here/calls"
for word; do job=${word%/logs}; done
job=${job##*/}
if [ -e "$here/$job-fails" ]; then /bin/cat "$here/$job-fails" >&2; exit 1; fi
/bin/cat "$here/$job"
"#;

fn host() -> TempDir {
    let scratch = scratch_dir("check-logs");
    write_script(SCRIPT, &scratch.path().join("gh")).unwrap();
    scratch
}

fn check(link: &str) -> PullRequestCheck {
    PullRequestCheck {
        name: "build".to_owned(),
        workflow: None,
        status: CiRunStatus::Failed,
        is_required: true,
        link: Some(link.to_owned()),
        is_skipped: false,
        has_log: true,
    }
}

fn job(number: u64) -> PullRequestCheck {
    check(&format!(
        "https://github.com/octocat/app/actions/runs/1/job/{number}"
    ))
}

async fn read(host: &TempDir, checks: Vec<PullRequestCheck>) -> Vec<CheckLog> {
    let tools = ToolSource::finding_only_those_in(host.path());
    read_check_logs(host.path(), PAGE, checks, tools).await
}

fn calls(host: &TempDir) -> String {
    std::fs::read_to_string(host.path().join("calls")).unwrap_or_default()
}

fn log(text: &str, cut_lines: usize) -> CheckLog {
    CheckLog::Read {
        text: text.to_owned(),
        cut_lines,
    }
}

#[tokio::test]
async fn each_log_is_read_from_its_jobs_endpoint_and_answered_in_the_order_asked() {
    let host = host();
    for number in 1..=6 {
        std::fs::write(
            host.path().join(number.to_string()),
            format!("2026-11-19T01:02:03.4Z ##[error]job {number}\nPost job cleanup.\n"),
        )
        .unwrap();
    }

    let logs = read(&host, (1..=6).rev().map(job).collect()).await;

    let expected: Vec<CheckLog> = (1..=6)
        .rev()
        .map(|it| log(&format!("##[error]job {it}"), 0))
        .collect();
    assert_eq!(logs, expected);
    let asked = "<api><--hostname><github.com><--allow-escape-sequences>\
                 <repos/octocat/app/actions/jobs/3/logs>\n";
    assert!(calls(&host).contains(asked), "{}", calls(&host));
}

#[tokio::test]
async fn a_log_past_what_a_tools_answer_keeps_is_still_read_to_its_end() {
    let host = host();
    let mut output = String::new();
    let mut lines = 0;
    while output.len() < 2 * OUTPUT_KEPT {
        lines += 1;
        writeln!(output, "2026-11-19T01:02:03.4Z line {lines} of a long log").unwrap();
    }
    output.push_str("2026-11-19T01:02:03.4Z ##[error]the failure\n");
    std::fs::write(host.path().join("1"), output).unwrap();

    let logs = read(&host, vec![job(1)]).await;

    let CheckLog::Read { text, cut_lines } = &logs[0] else {
        panic!("{logs:?}");
    };
    assert!(text.ends_with("\n##[error]the failure"), "{text}");
    assert_eq!(text.lines().count() + cut_lines, lines + 1);
}

#[tokio::test]
async fn one_log_that_fails_says_why_and_holds_back_no_other() {
    let host = host();
    std::fs::write(host.path().join("1-fails"), "gh: Not Found (HTTP 404)\n").unwrap();
    std::fs::write(host.path().join("2"), "boom").unwrap();

    let logs = read(&host, vec![job(1), job(2)]).await;

    let failure = ServiceReadFailure::Said("gh: Not Found (HTTP 404)".to_owned());
    assert_eq!(logs, [CheckLog::Failed(failure), log("boom", 0)]);
}

#[tokio::test]
async fn another_cis_check_is_never_asked_about() {
    let host = host();
    let link = "https://evil.example/octocat/app/actions/runs/1/job/2";

    assert_eq!(
        read(&host, vec![check(link)]).await,
        [CheckLog::NotItsHosts]
    );
    assert_eq!(calls(&host), "");
}

#[tokio::test]
async fn with_no_gh_every_log_says_it_could_not_be_read() {
    let host = scratch_dir("check-logs");

    assert_eq!(
        read(&host, vec![job(1), job(2)]).await,
        vec![CheckLog::Failed(ServiceReadFailure::NotRun); 2]
    );
}

#[tokio::test]
async fn a_stand_in_answers_the_log_it_was_given_and_no_gh_hears_of_it() {
    let host = host();
    let checks = json!([
        {"name": "build", "status": "failed", "log": "one\r\n\u{1b}[31mtwo\u{1b}[201~"},
        {"name": "lint", "status": "failed"},
    ]);
    let stand_in = json!({"pullRequests": [{
        "number": 7, "title": "Seven", "state": "open", "headBranch": "feat",
        "headCommit": "abc123", "headRepository": "octocat/app", "checks": checks,
    }]});
    let stand_in = ServiceStandIn::parse(&stand_in.to_string()).unwrap();
    let checks = stand_in.checks_of(&stand_in.pull_requests()[0]);
    let tools = ToolSource::StandIn(Arc::new(stand_in));

    let logs = read_check_logs(host.path(), PAGE, checks, tools).await;

    assert_eq!(logs, [log("one\ntwo", 0), CheckLog::NotItsHosts]);
    assert_eq!(calls(&host), "");
}
