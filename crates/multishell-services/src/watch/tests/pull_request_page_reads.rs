use multishell_core::shared::files_panel::ServicePage;
use multishell_subprocess::bounded_run::OUTPUT_KEPT;

use super::*;
use crate::github::review_threads::tests::{page, thread};
use crate::{LastRead, PullRequestCheck, PullRequestPageReading, ReviewThreads};

const HEAD: &str = "abc123";
const EVERY_CHECK_READ: &str = "gh pr checks https://github.com/octocat/app/pull/7 --json";

impl Project {
    /// The panel on `feat`'s page, with a failing required check and two pages
    /// of one thread each.
    fn showing_its_page(pace: ServicePace) -> Project {
        let mut project = Project::at_pace(pace);
        project.answers("gh-list", &json!([record(7, &json!({}))]));
        project.answers(
            "gh-checks",
            &json!([
                {"name": "build", "workflow": "CI", "bucket": "fail", "link": ""},
                {"name": "lint", "workflow": "CI", "bucket": "pass", "link": ""},
            ]),
        );
        project.answers(
            "gh-checks---required",
            &json!([{"name": "build", "workflow": "CI"}]),
        );
        project.answers("gh-head", &json!({"headRefOid": HEAD}));
        let first = json!([thread("a.rs", &json!({}))]);
        let second = json!([thread("b.rs", &json!({}))]);
        project.answers("gh-threads", &page(&first, Some("next")));
        project.answers("gh-threads-after=next", &page(&second, None));
        project.order.panel = Some(ServicePanel {
            worktree: project.top.clone(),
            page: Some(ServicePage::PullRequest),
            opened_runs: Vec::new(),
        });
        project
    }

    async fn page_where(
        &mut self,
        holds: impl Fn(&PullRequestPageReading) -> bool,
    ) -> PullRequestPageReading {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let event = tokio::time::timeout_at(deadline, self.events.recv())
                .await
                .expect("the awaited page came in time")
                .expect("the watch kept running");
            if let ServiceEvent::PullRequestPage { worktree, reading } = event
                && worktree == self.top
                && holds(&reading)
            {
                return reading;
            }
        }
    }
}

fn unread() -> ReviewThreads {
    ReviewThreads {
        pull_request: 7,
        threads: LastRead::default(),
    }
}

fn has_read_both(page: &PullRequestPageReading) -> bool {
    checks_in(page).is_some() && threads_in(page).is_some()
}

fn checks_in(page: &PullRequestPageReading) -> Option<&Vec<PullRequestCheck>> {
    page.checks.as_ref()?.checks.answer.as_ref()
}

fn threads_in(page: &PullRequestPageReading) -> Option<Vec<&str>> {
    let threads = page.threads.as_ref()?.threads.answer.as_ref()?;
    Some(threads.iter().map(|it| it.path.as_str()).collect())
}

#[tokio::test]
async fn the_page_shown_reads_its_checks_and_every_page_of_its_threads_once() {
    let mut project = Project::showing_its_page(PACE);
    project.send_order();
    let page = project.page_where(has_read_both).await;
    tokio::time::sleep(QUIET_SPELL).await;

    let checks = checks_in(&page).unwrap().iter();
    let checks: Vec<_> = checks
        .map(|it| (it.name.as_str(), it.status, it.is_required))
        .collect();
    assert_eq!(
        checks,
        [
            ("build", CiRunStatus::Failed, true),
            ("lint", CiRunStatus::Passed, false),
        ]
    );
    assert_eq!(threads_in(&page).unwrap(), ["a.rs", "b.rs"]);
    assert_eq!(project.calls(EVERY_CHECK_READ), 1);
    assert_eq!(project.asks_about("after=next"), 1);
}

#[tokio::test]
async fn a_page_of_threads_longer_than_other_answers_are_held_to_is_read_whole() {
    let mut project = Project::showing_its_page(PACE);
    let body = "x".repeat(OUTPUT_KEPT);
    let long = json!({"comments": {"nodes": [
        {"id": "c1", "author": null, "body": "Why?", "url": null},
        {"id": "c2", "author": null, "body": body, "url": null},
    ]}});
    project.answers("gh-threads", &page(&json!([thread("a.rs", &long)]), None));
    project.send_order();

    let page = project
        .page_where(|it| it.threads.as_ref().is_some_and(|it| it != &unread()))
        .await;

    let threads = page.threads.unwrap();
    assert_eq!(threads.threads.failure, None);
    assert_eq!(threads.threads.answer.unwrap()[0].replies[0].body, body);
}

#[tokio::test]
async fn nothing_is_read_past_the_list_until_the_page_shows() {
    let mut project = Project::showing_its_page(PACE);
    let panel = project.order.panel.clone();
    if let Some(panel) = project.order.panel.as_mut() {
        panel.page = Some(ServicePage::CiRuns);
    }
    project.send_order();
    project.branch_where(|it| it.pull_request.is_some()).await;
    tokio::time::sleep(QUIET_SPELL).await;
    let before_it_shows = project.calls("gh pr checks") + project.calls("gh api");

    project.order.panel = panel;
    project.send_order();
    project.page_where(has_read_both).await;

    assert_eq!(before_it_shows, 0);
}

#[tokio::test]
async fn a_failed_read_of_the_page_keeps_what_it_last_read_and_says_why() {
    let poll = Duration::from_millis(100);
    let mut project = Project::showing_its_page(ServicePace { poll, ..PACE });
    project.send_order();
    project.page_where(has_read_both).await;

    project.says("gh-checks-fails", "checks unreachable");
    project.says("gh-threads-fails", "threads unreachable");
    let failure = |words: &str| Some(ServiceReadFailure::Said(words.to_owned()));
    let page = project
        .page_where(|page| {
            let failed = |it: &Option<ServiceReadFailure>| it.is_some();
            page.checks
                .as_ref()
                .is_some_and(|it| failed(&it.checks.failure))
                && page
                    .threads
                    .as_ref()
                    .is_some_and(|it| failed(&it.threads.failure))
        })
        .await;

    assert!(has_read_both(&page));
    assert_eq!(
        page.checks.unwrap().checks.failure,
        failure("checks unreachable")
    );
    assert_eq!(
        page.threads.unwrap().threads.failure,
        failure("threads unreachable")
    );
}

#[tokio::test]
async fn a_head_moved_past_the_list_drops_the_checks_and_reads_the_list_again() {
    let mut project = Project::showing_its_page(PACE);
    project.answers("gh-head", &json!({"headRefOid": "def456"}));
    project.send_order();
    project
        .page_where(|it| {
            it.checks
                .as_ref()
                .is_some_and(|it| it.checks.answer.is_none())
        })
        .await;

    project.answers(
        "gh-list",
        &json!([record(7, &json!({"headRefOid": "def456"}))]),
    );
    project.push_a_commit();
    let page = project.page_where(|it| checks_in(it).is_some()).await;

    assert_eq!(page.checks.unwrap().head_commit, "def456");
}

#[tokio::test]
async fn a_merged_one_reads_its_checks_once_and_lists_no_threads() {
    let poll = Duration::from_millis(100);
    let mut project = Project::showing_its_page(ServicePace { poll, ..PACE });
    let merged = json!({"state": "MERGED"});
    project.answers("gh-list", &json!([record(7, &merged)]));
    project.send_order();
    let page = project.page_where(|it| checks_in(it).is_some()).await;
    tokio::time::sleep(QUIET_SPELL).await;

    assert_eq!(page.threads, None);
    assert_eq!(project.calls(EVERY_CHECK_READ), 1);
    assert_eq!(project.calls("gh api"), 0);
}

#[tokio::test]
async fn checks_under_way_are_asked_about_at_the_shorter_pace() {
    let under_way = Duration::from_millis(100);
    let mut project = Project::showing_its_page(ServicePace { under_way, ..PACE });
    project.answers(
        "gh-checks",
        &json!([{"name": "build", "workflow": "CI", "bucket": "pending"}]),
    );
    project.send_order();

    project.until(|it| it.calls(EVERY_CHECK_READ) >= 3).await;
}

#[tokio::test]
async fn the_page_is_emptied_once_the_projects_pull_requests_are_turned_off() {
    let mut project = Project::showing_its_page(PACE);
    project.send_order();
    project.page_where(has_read_both).await;

    project.order.projects[0].integrations = vec![ServiceIntegration::CircleCi];
    project.send_order();
    project
        .page_where(|it| *it == PullRequestPageReading::default())
        .await;
}

#[tokio::test]
async fn the_threads_are_dropped_and_the_checks_kept_once_the_panel_moves_on() {
    let mut project = Project::showing_its_page(PACE);
    project.send_order();
    project.page_where(has_read_both).await;

    project.order.panel = None;
    project.send_order();
    let page = project.page_where(|it| it.threads.is_none()).await;

    assert!(checks_in(&page).is_some());
}
