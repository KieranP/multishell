use multishell_core::shared::files_panel::ServicePage;

use super::*;
use crate::{CiPageReading, CiRunDetails, CiWorkflow};

/// A run polled often enough to be seen moving in a test.
const LIVELY: ServicePace = ServicePace {
    poll: Duration::from_millis(100),
    under_way: Duration::from_millis(100),
    ..PACE
};

const REPORT: &str = "circleci-run-r1---failure-report";
const REPORT_READ: &str = "circleci run get r1 --failure-report";
const WORKFLOWS_READ: &str = "circleci run get r1 --json";
const HISTORY_READ: &str = "circleci run list --json --limit 10 --branch feat";

fn workflow(name: &str, outcome: &str) -> Value {
    json!({
        "name": name,
        "phase": "ended",
        "outcome": outcome,
        "jobs": [{"id": "j1", "name": "test", "phase": "ended", "outcome": outcome}],
    })
}

impl Project {
    /// The panel on `feat`'s CI page, `r1` its newest run and `ci` its workflow,
    /// whose failed job reports `broke`.
    fn showing_its_runs(pace: ServicePace, phase: &str, outcome: &str) -> Project {
        let mut project = Project::at_pace(pace);
        project.lists_run("r1", phase, outcome);
        project.answers(
            "circleci-run-r1",
            &json!({"workflows": [workflow("ci", outcome)]}),
        );
        project.reports("broke");
        project.opens(&[]);
        project
    }

    /// `feat`'s row has failed `r3`, and its list failed `r3`, running `r2` and
    /// failed `r1`, each with a workflow named for it and a job that `broke`.
    fn listing_three_runs() -> Project {
        let project = Project::showing_its_runs(LIVELY, "ended", "failed");
        project.lists_run("r3", "ended", "failed");
        project.lists_history(&[
            run("r3", "feat", "ended", "failed"),
            run("r2", "feat", "started", ""),
            run("r1", "feat", "ended", "failed"),
        ]);
        for id in ["r1", "r2", "r3"] {
            let name = format!("ci-{id}");
            project.answers(
                &format!("circleci-run-{id}"),
                &json!({"workflows": [workflow(&name, "failed")]}),
            );
            project.says(
                &format!("circleci-run-{id}---failure-report"),
                &format!("## workflow: {name}\n### job: test (execution 0)\nbroke\n"),
            );
        }
        project
    }

    /// Sent with the next order.
    fn opens(&mut self, runs: &[&str]) {
        self.order.panel = Some(ServicePanel {
            worktree: self.top.clone(),
            page: Some(ServicePage::CiRuns),
            opened_runs: runs.iter().map(|it| (*it).to_owned()).collect(),
        });
    }

    /// As the row's and the branch's only run.
    fn lists_run(&self, id: &str, phase: &str, outcome: &str) {
        let run = run(id, "feat", phase, outcome);
        self.answers("circleci-list", &json!([run]));
        self.lists_history(&[run]);
    }

    fn lists_history(&self, runs: &[Value]) {
        self.answers("circleci-feat", &json!(runs));
    }

    fn reads_of(&self, run: &str) -> usize {
        self.calls(&format!("circleci run get {run} --json"))
    }

    fn reports(&self, text: &str) {
        let printed = format!("## workflow: ci\n### job: test (execution 0)\n{text}\n");
        self.says(REPORT, &printed);
    }

    async fn ci_page_where(&mut self, holds: impl Fn(&CiPageReading) -> bool) -> CiPageReading {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let event = tokio::time::timeout_at(deadline, self.events.recv())
                .await
                .expect("the awaited page came in time")
                .expect("the watch kept running");
            if let ServiceEvent::CiPage { worktree, reading } = event
                && worktree == self.top
                && holds(&reading)
            {
                return reading;
            }
        }
    }
}

fn workflows_in(page: &CiPageReading) -> Option<&Vec<CiWorkflow>> {
    page.details_of("r1")?.workflows.answer.as_ref()
}

fn reported(page: &CiPageReading) -> Option<String> {
    let report = page.details_of("r1")?.report.answer.as_ref()?;
    Some(report.excerpt_of("ci", "test")?.text)
}

fn listed(page: &CiPageReading) -> Vec<&str> {
    let runs = page.history.iter().flat_map(|it| it.listed());
    runs.map(|it| it.id.as_str()).collect()
}

fn has_read(run: &str) -> impl Fn(&CiPageReading) -> bool {
    move |page| page.details_of(run).is_some()
}

fn details(page: &CiPageReading) -> &CiRunDetails {
    page.details_of("r1").unwrap()
}

fn lists_workflow(name: &str) -> impl Fn(&CiPageReading) -> bool {
    move |page| workflows_in(page).is_some_and(|it| it.iter().any(|it| it.name == name))
}

#[tokio::test]
async fn the_page_shown_reads_a_failed_runs_workflows_and_report_once() {
    let mut project = Project::showing_its_runs(LIVELY, "ended", "failed");
    project.send_order();
    let page = project.ci_page_where(|it| workflows_in(it).is_some()).await;
    tokio::time::sleep(QUIET_SPELL).await;

    let workflow = &workflows_in(&page).unwrap()[0];
    assert_eq!(
        (workflow.name.as_str(), workflow.status),
        ("ci", CiRunStatus::Failed)
    );
    assert_eq!(workflow.jobs[0].id.as_deref(), Some("j1"));
    assert_eq!(reported(&page).as_deref(), Some("broke"));
    assert_eq!(project.calls(WORKFLOWS_READ), 1);
    assert_eq!(project.calls(REPORT_READ), 1);
}

#[tokio::test]
async fn a_failing_runs_report_is_read_only_once_it_ends() {
    let mut project = Project::showing_its_runs(LIVELY, "running", "failing");
    project.send_order();
    project.until(|it| it.calls(WORKFLOWS_READ) >= 3).await;
    let while_it_runs = project.calls(REPORT_READ);

    project.lists_run("r1", "ended", "failed");
    let page = project.ci_page_where(|it| reported(it).is_some()).await;

    assert_eq!(while_it_runs, 0);
    assert_eq!(reported(&page).as_deref(), Some("broke"));
}

#[tokio::test]
async fn a_run_that_passed_is_asked_for_no_report() {
    let mut project = Project::showing_its_runs(LIVELY, "ended", "succeeded");
    project.send_order();
    let page = project.ci_page_where(|it| workflows_in(it).is_some()).await;
    tokio::time::sleep(QUIET_SPELL).await;

    assert_eq!(details(&page).report.answer, None);
    assert_eq!(project.calls(WORKFLOWS_READ), 1);
    assert_eq!(project.calls(REPORT_READ), 0);
}

#[tokio::test]
async fn a_report_that_fails_to_read_says_why_beside_the_workflows_and_is_asked_again() {
    let mut project = Project::showing_its_runs(LIVELY, "ended", "failed");
    let fails = format!("{REPORT}-fails");
    project.says(&fails, "unreachable\nretry");
    project.send_order();
    let page = project.ci_page_where(|it| workflows_in(it).is_some()).await;
    let failed = details(&page);

    std::fs::remove_file(project.bin().join(&fails)).unwrap();
    let read_again = project.ci_page_where(|it| reported(it).is_some()).await;

    assert_eq!(
        failed.report,
        Err(ServiceReadFailure::Said("unreachable".to_owned())).into()
    );
    assert_eq!(failed.workflows.failure, None);
    assert_eq!(details(&read_again).report.failure, None);
}

#[tokio::test]
async fn a_rerun_that_passes_between_two_reads_drops_the_report_of_the_attempt_before() {
    let mut project = Project::showing_its_runs(LIVELY, "ended", "failed");
    project.send_order();
    project.ci_page_where(|it| reported(it).is_some()).await;

    project.lists_run("r1", "ended", "succeeded");
    let page = project.ci_page_where(|it| reported(it).is_none()).await;

    assert!(lists_workflow("ci")(&page));
}

#[tokio::test]
async fn nothing_is_read_of_a_run_until_the_ci_page_shows() {
    let mut project = Project::showing_its_runs(PACE, "ended", "failed");
    let panel = project.order.panel.clone();
    if let Some(panel) = project.order.panel.as_mut() {
        panel.page = Some(ServicePage::PullRequest);
    }
    project.send_order();
    project.branch_where(|it| it.ci_run.is_some()).await;
    tokio::time::sleep(QUIET_SPELL).await;
    let before_it_shows = project.calls("circleci run get");

    project.order.panel = panel;
    project.send_order();
    project.ci_page_where(|it| workflows_in(it).is_some()).await;

    assert_eq!(before_it_shows, 0);
}

#[tokio::test]
async fn a_run_under_way_is_read_at_the_shorter_pace_and_once_more_as_it_ends() {
    let mut project = Project::showing_its_runs(LIVELY, "started", "");
    project.send_order();
    project
        .until(|it| it.calls("circleci run get r1") >= 3)
        .await;

    project.answers(
        "circleci-run-r1",
        &json!({"workflows": [workflow("over", "succeeded")]}),
    );
    project.lists_run("r1", "ended", "succeeded");
    project
        .branch_where(|it| it.ci_run.as_ref().is_some_and(|run| run.is_finished))
        .await;
    tokio::time::sleep(QUIET_SPELL).await;
    let at_its_end = project.calls("circleci run get r1");
    tokio::time::sleep(QUIET_SPELL).await;

    assert_eq!(project.calls("circleci run get r1"), at_its_end);
    project.order.panel = None;
    project.send_order();
    project.opens(&[]);
    project.send_order();
    project.ci_page_where(lists_workflow("over")).await;
}

#[tokio::test]
async fn a_rerun_drops_the_workflows_and_report_of_the_attempt_before_it() {
    let mut project = Project::showing_its_runs(LIVELY, "ended", "failed");
    project.send_order();
    project.ci_page_where(lists_workflow("ci")).await;

    project.says("circleci-run-r1-fails", "unreachable");
    project.lists_run("r1", "started", "");
    let page = project
        .ci_page_where(|it| {
            it.details_of("r1")
                .is_some_and(|it| it.workflows.failure.is_some())
        })
        .await;

    assert_eq!(workflows_in(&page), None);
    assert_eq!(details(&page).report.answer, None);
}

#[tokio::test]
async fn a_newer_run_takes_the_place_of_the_one_before_at_once() {
    let mut project = Project::showing_its_runs(PACE, "ended", "failed");
    project.answers(
        "circleci-run-r2",
        &json!({"workflows": [workflow("second", "succeeded")]}),
    );
    project.send_order();
    project
        .ci_page_where(|it| lists_workflow("ci")(it) && listed(it) == ["r1"])
        .await;

    project.lists_run("r2", "ended", "succeeded");
    project.push_a_commit();
    let has_let_go_of_r1 = |it: &CiPageReading| it.details_of("r1").is_none();
    let page = project
        .ci_page_where(|it| has_read("r2")(it) && has_let_go_of_r1(it))
        .await;

    let workflows = page.details_of("r2").unwrap().workflows.answer.as_ref();
    assert_eq!(workflows.unwrap()[0].name, "second");
    assert_eq!(listed(&page), ["r2"]);
}

#[tokio::test]
async fn a_failed_read_keeps_the_workflows_it_last_read_and_says_why() {
    let mut project = Project::showing_its_runs(LIVELY, "started", "");
    project.send_order();
    project.ci_page_where(lists_workflow("ci")).await;

    project.says("circleci-run-r1-fails", "unreachable\nretry");
    let page = project
        .ci_page_where(|it| {
            it.details_of("r1")
                .is_some_and(|it| it.workflows.failure.is_some())
        })
        .await;

    assert!(lists_workflow("ci")(&page));
    assert_eq!(
        details(&page).workflows.failure,
        Some(ServiceReadFailure::Said("unreachable".to_owned()))
    );
}

#[tokio::test]
async fn the_page_is_emptied_once_ci_is_turned_off() {
    let mut project = Project::showing_its_runs(PACE, "ended", "failed");
    project.send_order();
    project.ci_page_where(lists_workflow("ci")).await;

    project.order.projects[0].integrations = vec![ServiceIntegration::GitHub];
    project.send_order();

    project
        .ci_page_where(|it| *it == CiPageReading::default())
        .await;
}

#[tokio::test]
async fn a_worktree_the_panel_left_keeps_its_list_but_no_runs_details() {
    let mut project = Project::showing_its_runs(PACE, "ended", "failed");
    project.send_order();
    project
        .ci_page_where(|it| lists_workflow("ci")(it) && !listed(it).is_empty())
        .await;

    project.order.panel = None;
    project.send_order();
    let left = project.ci_page_where(|it| it.details.is_empty()).await;
    project.opens(&[]);
    project.send_order();
    project.ci_page_where(lists_workflow("ci")).await;

    assert_eq!(listed(&left), ["r1"]);
    assert_eq!(project.calls(HISTORY_READ), 1);
    assert_eq!(project.calls(WORKFLOWS_READ), 2);
}

#[tokio::test]
async fn the_page_lists_the_branchs_runs_and_reads_only_the_newest_ones_workflows() {
    let mut project = Project::listing_three_runs();
    project.send_order();
    let page = project
        .ci_page_where(|it| !listed(it).is_empty() && has_read("r3")(it))
        .await;
    tokio::time::sleep(QUIET_SPELL).await;

    assert_eq!(listed(&page), ["r3", "r2", "r1"]);
    assert!(project.calls(HISTORY_READ) > 0);
    assert_eq!(["r1", "r2", "r3"].map(|it| project.reads_of(it)), [0, 0, 1]);
}

#[tokio::test]
async fn a_finished_run_opened_is_read_once_with_its_report_and_kept_once_closed() {
    let mut project = Project::listing_three_runs();
    project.opens(&["r1"]);
    project.send_order();
    let opened = project.ci_page_where(has_read("r1")).await;
    tokio::time::sleep(QUIET_SPELL).await;
    for runs in [&[][..], &["r1"]] {
        project.opens(runs);
        project.send_order();
        tokio::time::sleep(QUIET_SPELL).await;
    }

    let report = details(&opened).report.answer.as_ref().unwrap();
    assert_eq!(report.excerpt_of("ci-r1", "test").unwrap().text, "broke");
    assert_eq!(project.reads_of("r1"), 1);
    assert_eq!(project.calls(REPORT_READ), 1);
}

#[tokio::test]
async fn a_run_under_way_is_read_at_the_pace_only_while_it_is_open() {
    let mut project = Project::listing_three_runs();
    project.opens(&["r2"]);
    project.send_order();
    project.until(|it| it.reads_of("r2") >= 3).await;

    project.opens(&[]);
    project.send_order();
    tokio::time::sleep(QUIET_SPELL).await;
    let once_closed = project.reads_of("r2");
    tokio::time::sleep(QUIET_SPELL).await;

    assert_eq!(project.reads_of("r2"), once_closed);
}

#[tokio::test]
async fn runs_read_again_to_the_same_answer_tell_the_app_nothing() {
    let mut project = Project::listing_three_runs();
    project.lists_history(&[
        run("r3", "feat", "started", ""),
        run("r2", "feat", "started", ""),
    ]);
    project.opens(&["r2"]);
    project.send_order();
    project
        .until(|it| it.reads_of("r2") >= 2 && it.reads_of("r3") >= 2)
        .await;
    tokio::time::sleep(QUIET_SPELL).await;
    while project.events.try_recv().is_ok() {}
    let reads_before = project.reads_of("r2");

    tokio::time::sleep(QUIET_SPELL).await;

    assert!(project.reads_of("r2") > reads_before);
    while let Ok(event) = project.events.try_recv() {
        let is_page = matches!(event, ServiceEvent::CiPage { .. });
        assert!(!is_page);
    }
}

#[tokio::test]
async fn an_answer_that_comes_once_its_run_is_closed_is_filed_under_that_run_alone() {
    let mut project = Project::listing_three_runs();
    project.send_order();
    project.ci_page_where(has_read("r3")).await;
    project.says("circleci-r1-waits", "");
    project.opens(&["r1"]);
    project.send_order();
    project.until(|it| it.reads_of("r1") == 1).await;

    project.opens(&["r2"]);
    project.send_order();
    project.ci_page_where(has_read("r2")).await;
    std::fs::remove_file(project.bin().join("circleci-r1-waits")).unwrap();
    let page = project.ci_page_where(has_read("r1")).await;

    for run in ["r1", "r2", "r3"] {
        let workflows = page
            .details_of(run)
            .unwrap()
            .workflows
            .answer
            .as_ref()
            .unwrap();
        assert_eq!(workflows[0].name, format!("ci-{run}"));
    }
}

#[tokio::test]
async fn an_answer_for_a_worktree_since_left_is_dropped_and_asked_for_on_its_return() {
    let mut project = Project::listing_three_runs();
    project.opens(&["r1"]);
    project.says("circleci-r1-waits", "");
    project.send_order();
    project.until(|it| it.reads_of("r1") == 1).await;

    project.order.panel = None;
    project.send_order();
    tokio::time::sleep(QUIET_SPELL).await;
    while project.events.try_recv().is_ok() {}
    std::fs::remove_file(project.bin().join("circleci-r1-waits")).unwrap();
    tokio::time::sleep(QUIET_SPELL).await;
    while let Ok(event) = project.events.try_recv() {
        if let ServiceEvent::CiPage { reading, .. } = event {
            assert_eq!(reading.details, []);
        }
    }

    project.opens(&["r1"]);
    project.send_order();
    project.ci_page_where(has_read("r1")).await;
    assert_eq!(project.reads_of("r1"), 2);
}

#[tokio::test]
async fn a_failed_list_read_keeps_the_runs_before_it_and_is_not_asked_again_at_once() {
    let mut project = Project::listing_three_runs();
    project.send_order();
    project.ci_page_where(|it| !listed(it).is_empty()).await;

    project.says("circleci-feat-fails", "unreachable\nretry");
    let page = project
        .ci_page_where(|it| {
            it.history
                .as_ref()
                .is_some_and(|it| it.runs.failure.is_some())
        })
        .await;

    assert_eq!(listed(&page), ["r3", "r2", "r1"]);
    assert_eq!(
        page.history.unwrap().runs.failure,
        Some(ServiceReadFailure::Said("unreachable".to_owned()))
    );

    let mut at_a_slow_pace = Project::showing_its_runs(PACE, "ended", "failed");
    at_a_slow_pace.says("circleci-feat-fails", "unreachable");
    at_a_slow_pace.send_order();
    at_a_slow_pace
        .ci_page_where(|it| it.history.is_some())
        .await;
    tokio::time::sleep(QUIET_SPELL).await;
    assert_eq!(at_a_slow_pace.calls(HISTORY_READ), 1);
}

#[tokio::test]
async fn a_run_of_another_repositorys_branch_of_the_same_name_is_not_listed() {
    let mut project = Project::showing_its_runs(PACE, "ended", "failed");
    let mut elsewhere = run("r9", "feat", "ended", "succeeded");
    elsewhere["repository_url"] = json!("https://github.com/stranger/app");
    project.lists_history(&[elsewhere, run("r1", "feat", "ended", "failed")]);
    project.send_order();

    let page = project.ci_page_where(|it| it.history.is_some()).await;

    assert_eq!(listed(&page), ["r1"]);
}

#[tokio::test]
async fn an_earlier_run_rerun_to_another_failure_has_its_report_read_again() {
    let mut project = Project::listing_three_runs();
    project.opens(&["r1"]);
    project.send_order();
    project.ci_page_where(has_read("r1")).await;

    let newest = run("r3", "feat", "ended", "failed");
    project.lists_history(&[newest.clone(), run("r1", "feat", "started", "")]);
    project
        .ci_page_where(|it| {
            it.details_of("r1")
                .is_some_and(|it| it.report.answer.is_none())
        })
        .await;
    project.says(
        REPORT,
        "## workflow: ci-r1\n### job: test (execution 0)\nbroke again\n",
    );
    project.lists_history(&[newest, run("r1", "feat", "ended", "failed")]);
    let page = project
        .ci_page_where(|it| {
            it.details_of("r1")
                .is_some_and(|it| it.report.answer.is_some())
        })
        .await;

    let report = details(&page).report.answer.as_ref().unwrap();
    let text = report.excerpt_of("ci-r1", "test").unwrap().text;
    assert_eq!(text, "broke again");
}

#[tokio::test]
async fn the_list_is_asked_under_the_name_now_followed_once_that_moves() {
    let mut project = Project::listing_three_runs();
    project.send_order();
    project.ci_page_where(|it| !listed(it).is_empty()).await;
    project.answers(
        "circleci-renamed",
        &json!([run("r7", "renamed", "ended", "succeeded")]),
    );

    git_in(
        &project.top,
        &["config", "branch.feat.merge", "refs/heads/renamed"],
    );
    git_in(
        &project.top,
        &["update-ref", "refs/remotes/origin/renamed", "HEAD"],
    );
    git_in(
        &project.top,
        &["update-ref", "-d", "refs/remotes/origin/feat"],
    );
    let page = project.ci_page_where(|it| listed(it) == ["r7"]).await;

    assert_eq!(page.history.unwrap().branch, "renamed");
}

#[tokio::test]
async fn no_list_is_asked_of_an_unpushed_branch_or_a_repository_with_no_ci_file() {
    let unpushed = Project::showing_its_runs(LIVELY, "ended", "failed");
    git_in(&unpushed.top, &["config", "--unset", "branch.feat.merge"]);
    git_in(
        &unpushed.top,
        &["update-ref", "-d", "refs/remotes/origin/feat"],
    );
    let unconfigured = Project::showing_its_runs(LIVELY, "ended", "failed");
    std::fs::remove_dir_all(unconfigured.top.join(".circleci")).unwrap();
    for mut project in [unpushed, unconfigured] {
        project.send_order();
        project.services_where(|it| it.ci_service.is_some()).await;
        tokio::time::sleep(QUIET_SPELL).await;

        assert_eq!(project.calls(HISTORY_READ), 0);
    }
}
