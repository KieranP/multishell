use multishell_core::shared::files_panel::ServicePage;

use super::*;
use crate::services::{CiPageReading, CiWorkflow};

/// A run polled often enough to be seen moving in a test.
const LIVELY: ServicePace = ServicePace {
    poll: Duration::from_millis(100),
    under_way: Duration::from_millis(100),
    ..PACE
};

const REPORT: &str = "circleci-run-r1---failure-report";
const REPORT_READ: &str = "circleci run get r1 --failure-report";
const WORKFLOWS_READ: &str = "circleci run get r1 --json";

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
        project.order.panel = Some(WatchedPanel {
            worktree: project.top.clone(),
            page: Some(ServicePage::CiRuns),
        });
        project
    }

    fn lists_run(&self, id: &str, phase: &str, outcome: &str) {
        self.answers("circleci-list", &json!([run(id, "feat", phase, outcome)]));
    }

    fn reports(&self, text: &str) {
        let printed = format!("## workflow: ci\n### job: test (execution 0)\n{text}\n");
        self.says(REPORT, &printed);
    }

    async fn ci_page_where(&mut self, holds: impl Fn(&CiPageReading) -> bool) -> CiPageReading {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let frame = tokio::time::timeout_at(deadline, self.frames.recv())
                .await
                .expect("the awaited page came in time")
                .expect("the watch kept running");
            if let Frame::Event(Event::GitState(GitStateEvent::CiPage { worktree, reading })) =
                frame
                && worktree == self.top
                && holds(&reading)
            {
                return reading;
            }
        }
    }
}

fn workflows_in(page: &CiPageReading) -> Option<&Vec<CiWorkflow>> {
    page.newest_run.as_ref()?.workflows.as_ref()
}

fn reported(page: &CiPageReading) -> Option<String> {
    let report = page.newest_run.as_ref()?.report.as_ref()?;
    Some(report.excerpt_of("ci", "test")?.text)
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
    assert_eq!(page.newest_run.as_ref().unwrap().run, "r1");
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

    assert_eq!(page.newest_run.unwrap().report, None);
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
    let details = page.newest_run.unwrap();

    std::fs::remove_file(project.bin().join(&fails)).unwrap();
    let read_again = project.ci_page_where(|it| reported(it).is_some()).await;

    assert_eq!(
        details.report_failure,
        Some(ServiceReadFailure::Said("unreachable".to_owned()))
    );
    assert_eq!((details.failure, details.report), (None, None));
    assert_eq!(read_again.newest_run.unwrap().report_failure, None);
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
    project.order.panel = Some(WatchedPanel {
        worktree: project.top.clone(),
        page: Some(ServicePage::CiRuns),
    });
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
            it.newest_run
                .as_ref()
                .is_some_and(|it| it.failure.is_some())
        })
        .await;

    assert_eq!(workflows_in(&page), None);
    assert_eq!(page.newest_run.unwrap().report, None);
}

#[tokio::test]
async fn a_newer_run_takes_the_place_of_the_one_before_at_once() {
    let mut project = Project::showing_its_runs(PACE, "ended", "failed");
    project.answers(
        "circleci-run-r2",
        &json!({"workflows": [workflow("second", "succeeded")]}),
    );
    project.send_order();
    project.ci_page_where(lists_workflow("ci")).await;

    project.lists_run("r2", "ended", "succeeded");
    project.push_a_commit();
    let page = project.ci_page_where(lists_workflow("second")).await;

    assert_eq!(page.newest_run.unwrap().run, "r2");
}

#[tokio::test]
async fn a_failed_read_keeps_the_workflows_it_last_read_and_says_why() {
    let mut project = Project::showing_its_runs(LIVELY, "started", "");
    project.send_order();
    project.ci_page_where(lists_workflow("ci")).await;

    project.says("circleci-run-r1-fails", "unreachable\nretry");
    let page = project
        .ci_page_where(|it| {
            it.newest_run
                .as_ref()
                .is_some_and(|it| it.failure.is_some())
        })
        .await;

    assert!(lists_workflow("ci")(&page));
    assert_eq!(
        page.newest_run.unwrap().failure,
        Some(ServiceReadFailure::Said("unreachable".to_owned()))
    );
}

#[tokio::test]
async fn the_page_is_emptied_once_ci_is_turned_off_or_the_panel_moves_on() {
    for turns_off in [true, false] {
        let mut project = Project::showing_its_runs(PACE, "ended", "failed");
        project.send_order();
        project.ci_page_where(lists_workflow("ci")).await;

        if turns_off {
            project.order.projects[0].integrations = vec![ServiceIntegration::GitHub];
        } else {
            project.order.panel = None;
        }
        project.send_order();
        project
            .ci_page_where(|it| *it == CiPageReading::default())
            .await;
    }
}
