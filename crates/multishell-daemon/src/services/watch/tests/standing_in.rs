use super::*;
use crate::git_watch::WatchedPanel;
use crate::services::{CiPageReading, PullRequestPageReading, ServiceStandIn};

/// `feat`'s pull request 70 with a failed check and a thread, and its failed run
/// `stood-in` with a workflow and what its job printed.
fn stand_in() -> Arc<ServiceStandIn> {
    stand_in_naming(70)
}

fn stand_in_naming(number: u64) -> Arc<ServiceStandIn> {
    let json = json!({
        "pullRequests": [{
            "number": number, "title": "Stood in", "state": "open", "headBranch": "feat",
            "headCommit": "abc123", "headRepository": "octocat/app",
            "checks": [{"name": "build", "status": "failed", "isRequired": true}],
            "threads": [{
                "id": "t", "path": "a.rs", "comments": [{"id": "c", "body": "Why?"}],
            }],
        }],
        "ciRuns": [{
            "id": "stood-in", "branch": "feat", "commit": "abc123", "status": "failed",
            "createdAt": "2026-12-01T10:00:00Z", "repository": "octocat/app",
            "workflows": [{
                "name": "ci", "status": "failed",
                "jobs": [{"id": "j", "name": "test", "status": "failed"}],
            }],
            "failures": [{"workflow": "ci", "job": "test", "text": "broke"}],
        }, {
            "id": "elsewhere", "branch": "feat", "commit": "abc123", "status": "passed",
            "repository": "stranger/app",
        }, {
            "id": "before", "branch": "feat", "commit": "aaa1111", "status": "passed",
            "repository": "octocat/app",
            "workflows": [{"name": "earlier", "status": "passed"}],
        }],
    });
    Arc::new(ServiceStandIn::parse(&json.to_string()).unwrap())
}

impl Project {
    /// What was heard of the pull request and the run, by when it was answered.
    async fn heard_standing_in(&mut self, stand_in: Option<Arc<ServiceStandIn>>) -> Heard {
        let mut answered = self.watch.stand_in_services(stand_in);
        let mut heard = Heard::default();
        let deadline = Instant::now() + PATIENCE;
        loop {
            let frame = tokio::select! {
                biased;
                Some(frame) = self.frames.recv() => frame,
                ended = &mut answered => {
                    ended.expect("the watch kept running");
                    return heard;
                }
                () = tokio::time::sleep_until(deadline) => panic!("never answered: {heard:?}"),
            };
            match frame {
                Frame::Event(Event::GitState(GitStateEvent::Services { services, .. })) => {
                    heard.reports += 1;
                    heard.services = Some(services);
                }
                Frame::Event(Event::GitState(GitStateEvent::PullRequestPage {
                    reading, ..
                })) => {
                    heard.page = Some(reading);
                }
                Frame::Event(Event::GitState(GitStateEvent::CiPage { reading, .. })) => {
                    heard.ci_page = Some(reading);
                }
                _ => {}
            }
        }
    }

    async fn reading_through_its_tools(number: u64) -> Project {
        let mut project = Project::new();
        project.answers("gh-list", &json!([record(number, &json!({}))]));
        project.answers(
            "circleci-list",
            &json!([run("r1", "feat", "ended", "failed")]),
        );
        project.send_order();
        project
            .branch_where(|it| it.pull_request.is_some() && it.ci_run.is_some())
            .await;
        project
    }

    fn every_call(&self) -> usize {
        self.calls("")
    }

    fn shows_page(&mut self, page: ServicePage) {
        self.order.panel = Some(WatchedPanel {
            worktree: self.top.clone(),
            page: Some(page),
            opened_runs: Vec::new(),
            is_read_behind: false,
        });
    }
}

#[derive(Debug, Default)]
struct Heard {
    reports: usize,
    services: Option<ProjectServices>,
    page: Option<PullRequestPageReading>,
    ci_page: Option<CiPageReading>,
}

impl Heard {
    fn number(&self) -> Option<u64> {
        let branch = self.services.as_ref()?.branches.get("feat")?;
        Some(branch.pull_request.as_ref()?.number)
    }

    fn run(&self) -> Option<&str> {
        let branch = self.services.as_ref()?.branches.get("feat")?;
        Some(branch.ci_run.as_ref()?.id.as_str())
    }
}

#[tokio::test]
async fn it_answers_in_place_of_both_tools_until_cleared_and_then_they_are_read_again() {
    let mut project = Project::reading_through_its_tools(7).await;
    let calls_before = project.every_call();

    let standing_in = project.heard_standing_in(Some(stand_in())).await;
    let calls_while_standing_in = project.every_call();
    let cleared = project.heard_standing_in(None).await;

    assert_eq!(
        (standing_in.number(), standing_in.run()),
        (Some(70), Some("stood-in"))
    );
    assert_eq!(calls_while_standing_in, calls_before);
    assert_eq!((cleared.number(), cleared.run()), (Some(7), Some("r1")));
}

#[tokio::test]
async fn one_stand_in_gives_way_to_the_next() {
    let mut project = Project::new();
    project.send_order();

    let first = project.heard_standing_in(Some(stand_in())).await;
    let second = project.heard_standing_in(Some(stand_in_naming(71))).await;

    assert_eq!((first.number(), second.number()), (Some(70), Some(71)));
}

#[tokio::test]
async fn a_tools_read_under_way_is_waited_out_and_its_answer_dropped() {
    let mut project = Project::new();
    project.answers("gh-list", &json!([record(7, &json!({}))]));
    project.says("gh-list-waits", "");
    project.send_order();
    project.until(|it| it.calls("gh pr list") == 1).await;

    let hold = project.bin().join("gh-list-waits");
    let releasing = tokio::spawn(async move {
        tokio::time::sleep(QUIET_SPELL).await;
        std::fs::remove_file(hold).unwrap();
    });
    let standing_in = project.heard_standing_in(Some(stand_in())).await;
    releasing.await.unwrap();
    tokio::time::sleep(QUIET_SPELL).await;
    let after = project.heard_standing_in(Some(stand_in())).await;

    assert_eq!(standing_in.number(), Some(70));
    assert_eq!(after.number(), Some(70));
}

#[tokio::test]
async fn a_stand_ins_read_under_way_never_lands_after_the_clear() {
    let mut project = Project::reading_through_its_tools(7).await;

    let setting = project.watch.stand_in_services(Some(stand_in()));
    let cleared = project.heard_standing_in(None).await;
    setting.await.unwrap();

    assert_eq!((cleared.number(), cleared.run()), (Some(7), Some("r1")));
    tokio::time::sleep(QUIET_SPELL).await;
    while let Ok(frame) = project.frames.try_recv() {
        if let Frame::Event(Event::GitState(GitStateEvent::Services { services, .. })) = frame {
            let shown = services.branches["feat"].pull_request.as_ref();
            assert_eq!(shown.map(|it| it.number), Some(7));
        }
    }
}

#[tokio::test]
async fn clearing_leaves_a_tool_that_was_not_installed_still_not_there() {
    let mut project = Project::new();
    for tool in ["gh", "circleci"] {
        std::fs::remove_file(project.bin().join(tool)).unwrap();
    }
    project.send_order();

    let standing_in = project.heard_standing_in(Some(stand_in())).await;
    let cleared = project.heard_standing_in(None).await;

    let services = standing_in.services.as_ref().unwrap();
    assert!(services.is_pull_request_host_installed && services.can_read_ci_runs);
    assert_eq!(standing_in.number(), Some(70));
    let services = cleared.services.unwrap();
    assert!(!services.is_pull_request_host_installed && !services.can_read_ci_runs);
    assert_eq!((services.pull_requests, services.ci_runs), (None, None));
    assert_eq!(services.branches["feat"].pull_request, None);
}

#[tokio::test]
async fn clearing_where_none_is_set_drops_nothing_and_reads_nothing() {
    let mut project = Project::reading_through_its_tools(7).await;
    tokio::time::sleep(QUIET_SPELL).await;
    while project.frames.try_recv().is_ok() {}
    let calls_before = project.every_call();

    let heard = project.heard_standing_in(None).await;
    tokio::time::sleep(QUIET_SPELL).await;

    assert_eq!(heard.reports, 0);
    assert_eq!(project.every_call(), calls_before);
}

#[tokio::test]
async fn a_repository_with_no_ci_file_shows_a_stand_ins_run() {
    let mut project = Project::new();
    std::fs::remove_dir_all(project.top.join(".circleci")).unwrap();
    project.send_order();

    let heard = project.heard_standing_in(Some(stand_in())).await;

    assert_eq!(heard.run(), Some("stood-in"));
}

#[tokio::test]
async fn a_projects_integrations_still_apply() {
    let mut project = Project::new();
    project.order.projects[0].integrations = vec![ServiceIntegration::CircleCi];
    project.send_order();

    let heard = project.heard_standing_in(Some(stand_in())).await;

    assert_eq!((heard.number(), heard.run()), (None, Some("stood-in")));
}

#[tokio::test]
async fn it_is_read_at_once_with_the_app_behind_another_and_nothing_is_after() {
    let mut project = Project::reading_through_its_tools(7).await;
    project.order.is_frontmost = false;
    project.send_order();
    let calls_before = project.every_call();

    let standing_in = project.heard_standing_in(Some(stand_in())).await;
    let calls_while_standing_in = project.every_call();
    let cleared = project.heard_standing_in(None).await;

    assert_eq!(standing_in.number(), Some(70));
    assert_eq!(calls_while_standing_in, calls_before);
    assert_eq!(cleared.number(), Some(7));
    let lists = project.calls("gh pr list");
    project.push_a_commit();
    tokio::time::sleep(QUIET_SPELL).await;
    assert_eq!(project.calls("gh pr list"), lists);
}

#[tokio::test]
async fn the_page_shown_is_read_before_it_answers() {
    for page in ServicePage::ALL {
        let mut project = Project::new();
        project.shows_page(page);
        project.send_order();

        let heard = project.heard_standing_in(Some(stand_in())).await;

        match page {
            ServicePage::PullRequest => {
                let page = heard.page.unwrap();
                let checks = page.checks.unwrap().checks.unwrap();
                assert_eq!(
                    (checks[0].name.as_str(), checks[0].is_required),
                    ("build", true)
                );
                assert_eq!(page.threads.unwrap().threads.unwrap()[0].text, "Why?");
            }
            ServicePage::CiRuns => {
                let page = heard.ci_page.unwrap();
                let listed = page.history.as_ref().unwrap().runs.iter();
                assert_eq!(
                    listed.map(|it| it.id.as_str()).collect::<Vec<_>>(),
                    ["stood-in", "before"]
                );
                assert_eq!(page.details_of("before"), None);
                let run = page.details_of("stood-in").unwrap();
                let jobs = &run.workflows.as_ref().unwrap()[0].jobs;
                assert_eq!(jobs[0].id.as_deref(), Some("j"));
                let report = run.report.as_ref().unwrap();
                assert_eq!(report.excerpt_of("ci", "test").unwrap().text, "broke");
            }
        }
        assert_eq!(project.calls("gh") + project.calls("circleci run"), 0);
    }
}

#[tokio::test]
async fn an_earlier_run_opened_is_answered_by_it_too() {
    let mut project = Project::new();
    project.shows_page(ServicePage::CiRuns);
    if let Some(panel) = &mut project.order.panel {
        panel.opened_runs = vec!["before".to_owned()];
    }
    project.send_order();

    let heard = project.heard_standing_in(Some(stand_in())).await;

    let page = heard.ci_page.unwrap();
    let workflows = page.details_of("before").unwrap().workflows.as_ref();
    assert_eq!(workflows.unwrap()[0].name, "earlier");
    assert_eq!(project.calls("circleci run"), 0);
}

#[tokio::test]
async fn a_watch_started_after_it_reads_through_it_from_the_first() {
    let project = Project::new();
    let (sender, frames) = mpsc::channel(64);
    let setup = ServiceWatchSetup {
        environment: Some(project.environment.clone()),
        pace: PACE,
        writes: PullRequestWrites::default(),
        stand_in: Some(stand_in()),
    };
    let watch = GitWatchHandle::start(sender, setup, Arc::default());
    let mut project = Project {
        watch,
        frames,
        ..project
    };
    project.send_order();

    let feat = project
        .branch_where(|it| it.pull_request.is_some() && it.ci_run.is_some())
        .await;

    assert_eq!(feat.pull_request.unwrap().number, 70);
    assert_eq!(project.calls("gh") + project.calls("circleci run"), 0);
}
