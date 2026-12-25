use std::path::Path;
use std::sync::Arc;

use multishell_daemon::RemoteRepository;
use serde_json::{Value, json};

use super::*;
use crate::ci_run::CiRunStatus;
use crate::circleci;
use crate::pull_request::{PullRequestBlocker, PullRequestReview, PullRequestState};
use crate::readings::ServiceReadFailure;
use crate::repository_address::CircleCiAddress;
use crate::tool_runner::InstalledTool;

fn pull_request(number: u64, with: &Value) -> Value {
    over(
        json!({
            "number": number,
            "title": "Add the thing",
            "state": "open",
            "headBranch": "feat",
            "headCommit": "abc123",
            "headRepository": "octocat/app",
        }),
        with,
    )
}

fn run(id: &str, with: &Value) -> Value {
    over(
        json!({"id": id, "branch": "feat", "commit": "abc123", "status": "passed"}),
        with,
    )
}

fn over(mut record: Value, with: &Value) -> Value {
    for (key, value) in with.as_object().unwrap() {
        record[key] = value.clone();
    }
    record
}

fn refusal(stand_in: &Value) -> String {
    ServiceStandIn::parse(&stand_in.to_string())
        .unwrap_err()
        .to_string()
}

fn read(stand_in: &Value) -> ServiceStandIn {
    ServiceStandIn::parse(&stand_in.to_string()).unwrap()
}

#[test]
fn an_empty_stand_in_answers_that_there_is_nothing() {
    let stand_in = read(&json!({}));

    assert!(stand_in.pull_requests().is_empty());
    assert!(stand_in.runs.is_empty());
}

#[test]
fn what_a_pull_request_leaves_out_is_as_a_new_one_has_it() {
    let stand_in = read(&json!({"pullRequests": [pull_request(7, &json!({"review": null}))]}));

    let found = &stand_in.pull_requests()[0];
    assert_eq!(found.url, "https://github.com/octocat/app/pull/7");
    assert_eq!(found.base_branch, "main");
    assert_eq!(found.state, PullRequestState::Open);
    assert_eq!(found.review, PullRequestReview::NotRequired);
    assert_eq!(found.blocker, None);
    assert!(!found.is_ready_to_merge && !found.auto_merges_when_ready);
}

#[test]
fn what_a_pull_request_gives_is_what_it_shows() {
    let stand_in = read(&json!({"pullRequests": [pull_request(7, &json!({
        "url": "https://git.example/7", "review": "approved", "blocker": "conflicts",
        "autoMergesWhenReady": true, "isReadyToMerge": true, "baseBranch": "release",
    }))]}));

    let found = &stand_in.pull_requests()[0];
    assert_eq!(found.url, "https://git.example/7");
    assert_eq!(found.base_branch, "release");
    assert_eq!(found.review, PullRequestReview::Approved);
    assert_eq!(found.blocker, Some(PullRequestBlocker::Conflicts));
    assert!(found.is_ready_to_merge && found.auto_merges_when_ready);
}

#[test]
fn pull_requests_of_two_repositories_with_one_number_keep_their_own_checks_and_threads() {
    let of = |repository: &str, check: &str| {
        let checks = json!([{"name": check, "status": "passed"}]);
        pull_request(1, &json!({"headRepository": repository, "checks": checks}))
    };
    let given = json!({"pullRequests": [of("octocat/a", "lint"), of("octocat/b", "build")]});
    let (listed, read_again) = (read(&given).pull_requests(), read(&given));

    let checks: Vec<String> = listed
        .iter()
        .flat_map(|it| read_again.checks_of(it))
        .map(|it| it.name)
        .collect();

    assert_eq!(checks, ["lint", "build"]);
    assert!(listed.iter().all(|it| read_again.threads_of(it).is_empty()));
}

#[test]
fn a_run_not_said_to_have_finished_has_unless_its_status_is_one_still_going() {
    let statuses = ["passed", "failed", "cancelled", "running", "on-hold"];
    let runs: Vec<Value> = statuses
        .iter()
        .map(|it| run(it, &json!({"status": it})))
        .collect();

    let stand_in = read(&json!({ "ciRuns": runs }));

    let finished: Vec<bool> = stand_in.runs.iter().map(|it| it.run.is_finished).collect();
    let under_way: Vec<bool> = stand_in
        .runs
        .iter()
        .map(|it| it.run.is_under_way())
        .collect();
    assert_eq!(finished, [true, true, true, false, false]);
    assert_eq!(under_way, [false, false, false, true, false]);
}

#[test]
fn both_lists_are_put_newest_first_with_the_undated_last_in_the_order_given() {
    let dated = |date: &str| json!({"updatedAt": date, "createdAt": date});
    let (older, newer) = (
        dated("2026-12-01T10:00:00Z"),
        dated("2026-12-01T10:00:00.5+00:00"),
    );
    let only = |with: &Value, key: &str| json!({ key: with[key] });
    let stand_in = read(&json!({
        "pullRequests": [
            pull_request(1, &json!({})),
            pull_request(2, &json!({})),
            pull_request(3, &only(&older, "updatedAt")),
            pull_request(4, &only(&dated("2026-12-02T10:00:00Z"), "updatedAt")),
        ],
        "ciRuns": [
            run("a", &json!({})),
            run("b", &only(&newer, "createdAt")),
            run("c", &only(&dated("2026-12-02T10:00:00Z"), "createdAt")),
        ],
    }));

    let numbers: Vec<u64> = stand_in
        .pull_requests()
        .iter()
        .map(|it| it.number)
        .collect();
    let runs: Vec<&str> = stand_in.runs.iter().map(|it| it.run.id.as_str()).collect();
    assert_eq!(numbers, [4, 3, 1, 2]);
    assert_eq!(runs, ["c", "b", "a"]);
}

#[test]
fn one_value_it_cannot_read_refuses_all_of_it_and_names_where() {
    let pull_requests = |with: Value| json!({"pullRequests": [pull_request(7, &with)]});
    let runs = |with: Value| json!({"ciRuns": [run("r1", &json!({})), run("r2", &with)]});
    let cases = [
        (
            json!({"pulls": []}),
            "at pulls: no stand-in field is named pulls",
        ),
        (
            pull_requests(json!({"titel": "x"})),
            "at pullRequests.0.titel: no stand-in field is named titel",
        ),
        (
            pull_requests(json!({"title": null})),
            "at pullRequests.0.title: title is missing",
        ),
        (
            pull_requests(json!({"headRepository": "../app"})),
            "at pullRequests.0.headRepository: ../app names no owner/name",
        ),
        (
            pull_requests(json!({"threads": [{"id": "t", "path": "a.rs", "comments": []}]})),
            "at pullRequests.0.threads.0.comments: a thread holds at least its first comment",
        ),
        (
            pull_requests(json!({"threads": [{"id": "t", "path": "a.rs", "resolved": true}]})),
            "at pullRequests.0.threads.0.resolved: no stand-in field is named resolved",
        ),
        (
            pull_requests(json!({"threads": [{
                "id": "t", "path": "a.rs", "comments": [{"id": "c", "body": "x", "login": "me"}],
            }]})),
            "at pullRequests.0.threads.0.comments.0.login: no stand-in field is named login",
        ),
        (
            pull_requests(json!({"checks": [{"name": "build", "status": "green"}]})),
            "at pullRequests.0.checks.0.status: green is not one of passed, failed, running, \
             on-hold, cancelled, unknown",
        ),
        (
            runs(json!({"createdAt": "yesterday"})),
            "at ciRuns.1.createdAt: yesterday is not an ISO 8601 date",
        ),
        (
            runs(
                json!({"workflows": [{"name": "ci", "status": "passed", "jobs": [{"name": "t"}]}]}),
            ),
            "at ciRuns.1.workflows.0.jobs.0.status: status is missing",
        ),
        (
            runs(json!({"id": "r1"})),
            "at ciRuns.1.id: run r1 is given twice",
        ),
        (json!({"ciRuns": ["r1"]}), "at ciRuns.0: expected an object"),
    ];
    for (stand_in, reason) in cases {
        assert_eq!(refusal(&stand_in), reason);
    }
    let not_json = ServiceStandIn::parse("{").unwrap_err().to_string();
    assert!(not_json.starts_with("not JSON: "), "{not_json}");
}

#[test]
fn a_number_is_given_twice_only_within_one_repository_and_base() {
    let of = |repository: &str, base: &str| {
        pull_request(
            7,
            &json!({"headRepository": repository, "baseBranch": base}),
        )
    };

    let apart = json!({"pullRequests": [
        of("octocat/app", "main"),
        of("octocat/other", "main"),
        of("octocat/app", "Main"),
    ]});
    let twice = json!({"pullRequests": [
        of("octocat/app", "main"),
        of("https://github.com/Octocat/App.git", "main"),
    ]});

    assert_eq!(read(&apart).pull_requests().len(), 3);
    assert_eq!(
        refusal(&twice),
        "at pullRequests.1.number: #7 into main is given twice"
    );
}

#[test]
fn its_checks_and_threads_are_those_given_under_the_pull_request_with_all_a_send_reads() {
    let stand_in = read(&json!({"pullRequests": [pull_request(7, &json!({
        "checks": [{
            "name": "build", "workflow": "CI", "status": "failed", "isRequired": true,
            "link": "https://ci.example/1", "log": "broke",
        }],
        "threads": [{
            "id": "t1", "path": "a.rs", "line": 3, "originalLine": 2, "isOutdated": true,
            "diffHunk": "@@",
            "comments": [
                {"id": "c1", "author": "octocat", "body": "Why?", "url": "https://h/1"},
                {"id": "c2", "body": "Because."},
            ],
        }],
    }))]}));

    let pull_request = &stand_in.pull_requests()[0];
    let check = &stand_in.checks_of(pull_request)[0];
    let thread = &stand_in.threads_of(pull_request)[0];
    assert_eq!(
        (check.status, check.is_required),
        (CiRunStatus::Failed, true)
    );
    assert_eq!(check.link.as_deref(), Some("https://ci.example/1"));
    assert_eq!((thread.line, thread.original_line), (Some(3), Some(2)));
    assert_eq!(
        (thread.id.as_str(), thread.diff_hunk.as_str()),
        ("t1", "@@")
    );
    assert_eq!(
        (thread.first.author.as_deref(), thread.text.as_str()),
        (Some("octocat"), "Why?")
    );
    let bodies: Vec<_> = thread.comments().map(|it| it.body.as_str()).collect();
    assert_eq!(bodies, ["Why?", "Because."]);
    assert!(check.has_log);
    assert_eq!(stand_in.log_of(&pull_request.url, check), Some("broke"));
    assert_eq!(stand_in.log_of("https://h/another", check), None);
    assert!(thread.is_outdated);
}

#[test]
fn a_repository_is_a_remotes_url_or_owner_and_name() {
    for text in [
        "octocat/app",
        "git@github.com:octocat/app.git",
        "https://github.com/octocat/app",
    ] {
        let stand_in = read(&json!({"ciRuns": [run("r1", &json!({"repository": text}))]}));
        let named = stand_in.runs[0].run.repository.clone().unwrap();
        let expected = RemoteRepository::from_owner_and_name("octocat/app").unwrap();
        assert!(named.is_same_as(&expected), "{text}");
    }
    for text in ["./app", "octocat/", "file:///srv/app", "app"] {
        let reason = refusal(&json!({"ciRuns": [run("r1", &json!({"repository": text}))]}));
        assert!(reason.ends_with("names no owner/name"), "{text}: {reason}");
    }
}

fn circleci_of(runs: Value) -> InstalledTool {
    InstalledTool::StandIn(Arc::new(read(&json!({ "ciRuns": runs }))))
}

fn on_no_service() -> CircleCiAddress {
    CircleCiAddress {
        slug: Err(ServiceReadFailure::NotHosted),
        runs_in: std::path::PathBuf::from("/"),
    }
}

#[tokio::test]
async fn each_run_reads_back_as_it_was_given() {
    let statuses = [
        "passed",
        "failed",
        "running",
        "on-hold",
        "cancelled",
        "unknown",
    ];
    let whole = run(
        "whole",
        &json!({
            "subject": "Guard the read", "createdAt": "2026-12-01T10:00:00Z",
            "repository": "octocat/app",
        }),
    );
    let failing = run("failing", &json!({"status": "failed", "isFinished": false}));
    let of_each_status = statuses.map(|it| run(it, &json!({"status": it})));
    let given = [vec![whole, failing], of_each_status.to_vec()].concat();

    let circleci = circleci_of(Value::Array(given));
    let runs = circleci::recent_runs(&circleci, &on_no_service())
        .await
        .unwrap();

    let held = &circleci.stand_in().unwrap().runs;
    assert_eq!(
        runs,
        held.iter().map(|it| it.run.clone()).collect::<Vec<_>>()
    );
    assert_eq!(runs.len(), 8);
}

#[tokio::test]
async fn one_branch_lists_the_newest_run_of_each_repository_on_it() {
    let on = |id: &str, branch: &str, repository: &str, hour: u32| {
        let date = format!("2026-12-01T{hour}:00:00Z");
        run(
            id,
            &json!({"branch": branch, "repository": repository, "createdAt": date}),
        )
    };
    let circleci = circleci_of(json!([
        on("old", "feat", "octocat/app", 10),
        on("new", "feat", "octocat/app", 12),
        on("elsewhere", "feat", "octocat/other", 11),
        on("main", "main", "octocat/app", 13),
    ]));

    let arguments = ["run", "list", "--json", "--limit", "1", "--branch", "feat"];
    let printed = circleci.read(&arguments, Path::new("/")).await.unwrap();
    let newest = circleci::newest_run_on(&circleci, &on_no_service(), "feat").await;

    let listed: Vec<Value> = serde_json::from_slice(&printed).unwrap();
    let ids: Vec<&str> = listed.iter().filter_map(|it| it["id"].as_str()).collect();
    assert_eq!(ids, ["new", "elsewhere"]);
    assert_eq!(newest.unwrap().unwrap().id, "new");
}

#[tokio::test]
async fn a_runs_workflows_and_each_failure_read_back_under_its_job() {
    let circleci = circleci_of(json!([run(
        "r1",
        &json!({
            "status": "failed",
            "workflows": [{
                "name": "ci", "status": "failed",
                "jobs": [{"id": "j", "name": "test", "status": "failed"}, {"name": "ok", "status": "on-hold"}],
            }],
            "failures": [
                {"workflow": "ci", "job": "test", "text": "broke"},
                {"job": "orphan", "text": "no workflow"},
                {"text": "no job"},
                {"workflow": "nightly", "text": "a whole workflow"},
            ],
        })
    )]));

    let workflows = circleci::workflows_of(&circleci, Path::new("/"), "r1").await;
    let report = circleci::failure_report_of(&circleci, Path::new("/"), "r1").await;

    assert_eq!(
        workflows.unwrap(),
        circleci.stand_in().unwrap().runs[0].workflows
    );
    let excerpts = report.unwrap().excerpts;
    let mut read: Vec<_> = excerpts
        .iter()
        .map(|it| (it.workflow.as_deref(), it.job.as_deref(), it.text.as_str()))
        .collect();
    read.sort_unstable();
    assert_eq!(
        read,
        [
            (None, None, "no job"),
            (None, Some("orphan"), "no workflow"),
            (Some("ci"), Some("test"), "broke"),
            (Some("nightly"), None, "a whole workflow"),
        ]
    );
}

#[tokio::test]
async fn a_call_it_has_no_answer_to_fails_and_starts_nothing() {
    let circleci = circleci_of(json!([]));

    for arguments in [&["run", "get", "gone", "--json"][..], &["pr", "merge", "7"]] {
        assert!(
            circleci.read(arguments, Path::new("/")).await.is_err(),
            "{arguments:?}"
        );
    }
}
