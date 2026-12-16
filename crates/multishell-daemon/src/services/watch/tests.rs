mod ci_page_reads;
mod page_reads;
mod reads_after_writes;
mod standing_in;

use multishell_core::model::settings::ServiceIntegration;
use multishell_test_support::scratch::write_script;
use serde_json::{Value, json};
use tempfile::TempDir;

use super::*;
use crate::git::test_repository::{git_in, repository};
use crate::git_watch::{GitWatchHandle, WatchedWorktree};
use crate::services::github::tests::record;
use crate::services::{
    BranchServices, CiRunStatus, PullRequestState, ServiceReadFailure, ServiceReadSource,
    ServiceStanding,
};

const PATIENCE: Duration = Duration::from_secs(20);
const NEVER: Duration = Duration::from_secs(3600);
const QUIET_SPELL: Duration = Duration::from_millis(700);

/// Each call is logged, held while its tool `waits`, and answered from a file a
/// test writes: `fails` first, then the branch's own or the whole list. A list of
/// checks exits 1, as `gh` does for a failing one.
const STUB: &str = r#"
here=${0%/*}; tool=${0##*/}
echo "$tool $*" >> "$here/calls"
while [ -e "$here/$tool-waits" ] || [ -e "$here/$tool-$2-waits" ] || [ -e "$here/$tool-$3-waits" ]
do /bin/sleep 0.02; done
case "$1 $2" in
  "version ") /bin/cat "$here/circleci-version"; exit ;;
  "repo view") echo '{"nameWithOwner":"octocat/app"}'; exit ;;
esac
answer="$here/$tool-list"
previous=
for word in "$@"; do
  case "$previous" in --head|--branch) answer="$here/$tool-$word" ;; esac
  previous=$word
done
exit_code=0
case "$1 $2" in
  "pr checks") answer="$here/gh-checks"; exit_code=1 ;;
  "pr view") answer="$here/gh-head" ;;
  "pr merge") answer="$here/gh-merge" ;;
  "api graphql") answer="$here/gh-threads" ;;
  "run get") answer="$here/circleci-run-$3" ;;
esac
for word in "$@"; do
  case "$word" in --required|--failure-report|after=*) answer="$answer-$word" ;; esac
done
if [ -e "$answer-fails" ]; then /bin/cat "$answer-fails" >&2; exit 1; fi
if [ -e "$answer" ]; then /bin/cat "$answer"; else echo '[]'; fi
exit $exit_code
"#;

const PACE: ServicePace = ServicePace {
    tick: Duration::from_millis(50),
    poll: NEVER,
    under_way: NEVER,
    activation: NEVER,
    settle: Duration::from_millis(50),
};

struct Project {
    scratch: TempDir,
    top: PathBuf,
    watch: GitWatchHandle,
    frames: mpsc::Receiver<Frame>,
    order: GitWatchOrder,
    environment: Arc<LoginEnvironment>,
    writes: PullRequestWrites,
}

impl Project {
    /// `feat` checked out and pushed to a hosted `origin`, with CircleCI's file.
    fn new() -> Project {
        Project::at_pace(PACE)
    }

    fn at_pace(pace: ServicePace) -> Project {
        let (scratch, top) = repository();
        git_in(
            &top,
            &[
                "remote",
                "add",
                "origin",
                "https://github.com/octocat/app.git",
            ],
        );
        git_in(&top, &["checkout", "-q", "-b", "feat"]);
        git_in(&top, &["config", "branch.feat.remote", "origin"]);
        git_in(&top, &["config", "branch.feat.merge", "refs/heads/feat"]);
        git_in(&top, &["update-ref", "refs/remotes/origin/feat", "HEAD"]);
        std::fs::create_dir(top.join(".circleci")).unwrap();
        std::fs::write(top.join(".circleci/config.yml"), "").unwrap();
        let bin = scratch.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        for tool in ["gh", "circleci"] {
            write_script(STUB, &bin.join(tool)).unwrap();
        }
        std::fs::write(bin.join("circleci-version"), "circleci 1.11.0 (cee10697)\n").unwrap();
        let environment = Arc::new(LoginEnvironment {
            shell: PathBuf::from("/bin/sh"),
            variables: HashMap::from([("PATH".to_owned(), bin.display().to_string())]),
            fallback_reason: None,
        });
        let writes = PullRequestWrites::default();
        let (sender, frames) = mpsc::channel(64);
        let setup = ServiceWatchSetup {
            environment: Some(environment.clone()),
            pace,
            writes: writes.clone(),
            stand_in: None,
        };
        let order = GitWatchOrder {
            projects: vec![WatchedProject {
                folder: top.clone(),
                default_branch_override: None,
                integrations: ServiceIntegration::ALL.to_vec(),
                worktrees: vec![WatchedWorktree {
                    folder: top.clone(),
                    branch: Some("feat".to_owned()),
                    is_primary: true,
                    is_bare: false,
                    is_wanted: true,
                    is_in_view: true,
                    is_in_worktree_folder: false,
                }],
            }],
            is_frontmost: true,
            ..GitWatchOrder::default()
        };
        Project {
            scratch,
            top,
            watch: GitWatchHandle::start(sender, setup, Arc::default()),
            frames,
            order,
            environment,
            writes,
        }
    }

    fn bin(&self) -> PathBuf {
        self.scratch.path().join("bin")
    }

    fn answers(&self, file: &str, answer: &Value) {
        std::fs::write(self.bin().join(file), answer.to_string()).unwrap();
    }

    fn says(&self, file: &str, words: &str) {
        std::fs::write(self.bin().join(file), words).unwrap();
    }

    fn send_order(&self) {
        self.watch.order(self.order.clone());
    }

    fn calls(&self, start: &str) -> usize {
        std::fs::read_to_string(self.bin().join("calls"))
            .unwrap_or_default()
            .lines()
            .filter(|it| it.starts_with(start))
            .count()
    }

    /// Past the lists, which every read asks, those of one branch.
    fn asks_about(&self, flag: &str) -> usize {
        std::fs::read_to_string(self.bin().join("calls"))
            .unwrap_or_default()
            .lines()
            .filter(|it| it.contains(flag))
            .count()
    }

    async fn services_where(
        &mut self,
        holds: impl Fn(&ProjectServices) -> bool,
    ) -> ProjectServices {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let frame = tokio::time::timeout_at(deadline, self.frames.recv())
                .await
                .expect("the awaited services came in time")
                .expect("the watch kept running");
            if let Frame::Event(Event::GitState(GitStateEvent::Services { services, .. })) = frame
                && holds(&services)
            {
                return services;
            }
        }
    }

    async fn branch_where(&mut self, holds: impl Fn(&BranchServices) -> bool) -> BranchServices {
        let services = self
            .services_where(|services| services.branches.get("feat").is_some_and(&holds))
            .await;
        services.branches["feat"].clone()
    }

    async fn until(&mut self, holds: impl Fn(&Project) -> bool) {
        let deadline = Instant::now() + PATIENCE;
        while !holds(self) {
            assert!(Instant::now() < deadline, "the awaited calls never came");
            tokio::time::sleep(Duration::from_millis(20)).await;
            while self.frames.try_recv().is_ok() {}
        }
    }

    fn push_a_commit(&self) -> String {
        git_in(&self.top, &["commit", "-q", "--allow-empty", "-m", "more"]);
        git_in(
            &self.top,
            &["update-ref", "refs/remotes/origin/feat", "HEAD"],
        );
        git_in(&self.top, &["rev-parse", "HEAD"])
    }
}

fn run(id: &str, branch: &str, phase: &str, outcome: &str) -> Value {
    json!({
        "id": id,
        "phase": phase,
        "current_outcome": outcome,
        "branch": branch,
        "revision": "abc1234",
        "repository_url": "https://github.com/octocat/app",
    })
}

#[tokio::test]
async fn a_pushed_branch_shows_the_pull_request_and_the_run_filed_under_its_name() {
    let mut project = Project::new();
    project.answers("gh-list", &json!([record(7, &json!({}))]));
    project.answers(
        "circleci-list",
        &json!([run("r1", "feat", "ended", "failed")]),
    );
    project.send_order();

    let feat = project
        .branch_where(|it| it.pull_request.is_some() && it.ci_run.is_some())
        .await;

    assert_eq!(feat.pull_request.unwrap().number, 7);
    assert_eq!(feat.ci_run.unwrap().status, CiRunStatus::Failed);
    assert_eq!(feat.upstream.unwrap().branch, "feat");
    assert_eq!(feat.read_problem, None);
    assert_eq!(project.asks_about("--head"), 0);
}

#[tokio::test]
async fn a_merged_pull_request_is_outgrown_once_its_branch_has_a_commit_past_its_head() {
    let mut project = Project::new();
    let head = git_in(&project.top, &["rev-parse", "HEAD"]);
    let merged = json!({"state": "MERGED", "headRefOid": head});
    project.answers("gh-list", &json!([record(7, &merged)]));
    project.send_order();
    let at_its_head = project.branch_where(|it| it.pull_request.is_some()).await;

    std::fs::write(project.top.join("more"), "more").unwrap();
    git_in(&project.top, &["add", "more"]);
    git_in(&project.top, &["commit", "-q", "-m", "more"]);
    let past_it = project.branch_where(|it| it.is_pull_request_outgrown).await;

    assert!(!at_its_head.is_pull_request_outgrown);
    assert_eq!(past_it.pull_request.unwrap().number, 7);
}

#[tokio::test]
async fn an_installed_host_is_told_of_though_every_project_has_every_integration_off() {
    let mut project = Project::new();
    project.order.projects[0].integrations = Vec::new();
    project.send_order();

    let services = project
        .services_where(|it| it.is_pull_request_host_installed)
        .await;

    assert_eq!((services.pull_requests, services.ci_runs), (None, None));
    assert_eq!(project.calls("gh"), 0);
}

#[tokio::test]
async fn a_failed_read_keeps_what_was_shown_and_says_why_and_how_old_it_is() {
    let mut project = Project::new();
    project.answers("gh-list", &json!([record(7, &json!({}))]));
    project.send_order();
    project.branch_where(|it| it.pull_request.is_some()).await;

    project.says("gh-list-fails", "error connecting to api.github.com\nretry");
    project.push_a_commit();
    let feat = project.branch_where(|it| it.read_problem.is_some()).await;

    assert_eq!(feat.pull_request.unwrap().number, 7);
    let problem = feat.read_problem.unwrap();
    assert_eq!(problem.source, ServiceReadSource::PullRequests);
    assert_eq!(
        problem.failure,
        ServiceReadFailure::Said("error connecting to api.github.com".to_owned())
    );
    assert!(problem.answer_age.is_some_and(|age| age < PATIENCE));
}

#[tokio::test]
async fn nothing_is_asked_behind_another_app_and_the_return_to_the_front_reads() {
    let mut project = Project::new();
    project.order.is_frontmost = false;
    project.send_order();
    tokio::time::sleep(QUIET_SPELL).await;
    let asked_behind = project.calls("gh") + project.calls("circleci run");

    project.order.is_frontmost = true;
    project.send_order();
    project
        .until(|it| it.calls("gh pr list --state all --limit 100") == 1)
        .await;

    assert_eq!(asked_behind, 0);
}

#[tokio::test]
async fn a_return_to_the_front_reads_again_only_past_the_shorter_pace() {
    for (activation, reads) in [(NEVER, 1), (Duration::ZERO, 2)] {
        let mut project = Project::at_pace(ServicePace { activation, ..PACE });
        project.send_order();
        project.until(|it| it.calls("circleci run list") > 0).await;
        tokio::time::sleep(QUIET_SPELL).await;

        for is_frontmost in [false, true] {
            project.order.is_frontmost = is_frontmost;
            project.send_order();
        }
        if reads == 2 {
            project
                .until(|it| it.calls("gh pr list --state all --limit 100") == 2)
                .await;
        }
        tokio::time::sleep(QUIET_SPELL).await;

        assert_eq!(project.calls("gh pr list --state all --limit 100"), reads);
    }
}

#[tokio::test]
async fn a_circleci_checked_during_the_first_read_asks_for_the_pull_requests_once() {
    let mut project = Project::new();
    project.says("gh-waits", "");
    project.says("circleci-waits", "");
    project.send_order();
    project
        .until(|it| it.calls("gh pr list") == 1 && it.calls("circleci version") == 1)
        .await;

    std::fs::remove_file(project.bin().join("circleci-waits")).unwrap();
    tokio::time::sleep(QUIET_SPELL).await;
    std::fs::remove_file(project.bin().join("gh-waits")).unwrap();
    project.until(|it| it.calls("circleci run list") > 0).await;
    tokio::time::sleep(QUIET_SPELL).await;

    assert_eq!(project.calls("gh pr list --state all --limit 100"), 1);
}

#[tokio::test]
async fn a_push_reads_the_services_again_before_their_pace() {
    let mut project = Project::new();
    project.send_order();
    project
        .services_where(|it| it.pull_requests.is_some_and(|it| it.has_answered))
        .await;

    project.answers("gh-list", &json!([record(8, &json!({}))]));
    let tip = project.push_a_commit();
    let feat = project.branch_where(|it| it.pull_request.is_some()).await;

    assert_eq!(feat.local_tip, Some(tip.clone()));
    assert_eq!(feat.upstream.unwrap().tip, Some(tip));
}

#[tokio::test]
async fn a_fetch_that_moved_nothing_is_still_followed_by_a_read() {
    let mut project = Project::new();
    project.send_order();
    project
        .until(|it| it.calls("gh pr list --state all --limit 100") == 1)
        .await;
    tokio::time::sleep(QUIET_SPELL).await;

    project.watch.fetch_noter(project.top.clone())();
    project
        .watch
        .read_branches(project.top.clone())
        .await
        .unwrap();

    project
        .until(|it| it.calls("gh pr list --state all --limit 100") == 2)
        .await;
}

#[tokio::test]
async fn an_integration_turned_off_drops_what_it_read_and_turned_on_reads_at_once() {
    let mut project = Project::new();
    project.answers("gh-list", &json!([record(7, &json!({}))]));
    project.answers(
        "circleci-list",
        &json!([run("r1", "feat", "ended", "failed")]),
    );
    project.send_order();
    project
        .branch_where(|it| it.pull_request.is_some() && it.ci_run.is_some())
        .await;

    project.order.projects[0].integrations = vec![ServiceIntegration::CircleCi];
    project.send_order();
    let off = project
        .services_where(|it| it.pull_requests.is_none())
        .await;
    project.answers("gh-list", &json!([record(9, &json!({}))]));
    project.order.projects[0].integrations = ServiceIntegration::ALL.to_vec();
    project.send_order();
    let on = project.branch_where(|it| it.pull_request.is_some()).await;

    assert_eq!(off.branches["feat"].pull_request, None);
    assert!(off.branches["feat"].ci_run.is_some());
    assert_eq!(on.pull_request.unwrap().number, 9);
}

#[tokio::test]
async fn a_circleci_from_before_the_run_commands_is_never_asked_for_runs() {
    let mut project = Project::new();
    project.says("circleci-version", "0.1.31425+7ba21d2\n");
    project.send_order();
    let services = project
        .services_where(|it| it.pull_requests.is_some_and(|it| it.has_answered))
        .await;
    tokio::time::sleep(QUIET_SPELL).await;

    assert_eq!(services.ci_runs, None);
    assert!(!services.can_read_ci_runs);
    assert_eq!(project.calls("circleci run"), 0);
}

#[tokio::test]
async fn a_circleci_able_to_read_is_told_of_though_every_integration_is_off_until_it_is_gone() {
    let mut project = Project::new();
    project.order.projects[0].integrations = Vec::new();
    project.send_order();
    project.services_where(|it| it.can_read_ci_runs).await;
    let asked = project.calls("circleci run");

    project.order.is_frontmost = false;
    project.send_order();
    std::fs::remove_file(project.bin().join("circleci")).unwrap();
    project.order.is_frontmost = true;
    project.send_order();
    project.services_where(|it| !it.can_read_ci_runs).await;

    assert_eq!(asked, 0);
}

#[tokio::test]
async fn a_tool_installed_while_the_app_was_behind_is_read_through_on_the_return() {
    let mut project = Project::new();
    let installed = project.bin().join("gh");
    let absent = project.bin().join("gh-not-yet");
    std::fs::rename(&installed, &absent).unwrap();
    project.send_order();
    project
        .services_where(|it| it.ci_runs.is_some_and(|runs| runs.has_answered))
        .await;
    let asked_before = project.calls("gh");

    project.order.is_frontmost = false;
    project.send_order();
    std::fs::rename(&absent, &installed).unwrap();
    project.order.is_frontmost = true;
    project.order.projects[0].integrations = vec![ServiceIntegration::GitHub];
    project.send_order();

    project.until(|it| it.calls("gh pr list") > 0).await;
    assert_eq!(asked_before, 0);
}

#[tokio::test]
async fn a_shown_run_under_way_is_asked_about_at_the_shorter_pace_and_a_hidden_one_is_not() {
    for (is_in_view, hastens) in [(true, true), (false, false)] {
        let pace = ServicePace {
            under_way: Duration::from_millis(100),
            ..PACE
        };
        let mut project = Project::at_pace(pace);
        project.answers("circleci-list", &json!([run("r1", "feat", "started", "")]));
        let other = project.scratch.path().join("other");
        git_in(
            &project.top,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "other",
                other.to_str().unwrap(),
            ],
        );
        let mut shown = project.order.projects[0].worktrees[0].clone();
        shown.folder = other;
        shown.branch = Some("other".to_owned());
        project.order.projects[0].worktrees[0].is_in_view = is_in_view;
        project.order.projects[0].worktrees.push(shown);
        project.send_order();
        project.branch_where(|it| it.ci_run.is_some()).await;

        if hastens {
            project
                .until(|it| it.calls("circleci run list --json --limit 50") > 3)
                .await;
        } else {
            tokio::time::sleep(QUIET_SPELL).await;
            assert_eq!(project.calls("circleci run list --json --limit 50"), 1);
        }
    }
}

#[tokio::test]
async fn a_branch_the_list_left_out_is_asked_alone_once_and_one_still_open_every_read() {
    for (state, expected, is_asked_once) in [
        ("MERGED", PullRequestState::Merged, true),
        ("OPEN", PullRequestState::Open, false),
    ] {
        let pace = ServicePace {
            poll: Duration::from_millis(100),
            ..PACE
        };
        let mut project = Project::at_pace(pace);
        project.answers("gh-feat", &json!([record(3, &json!({"state": state}))]));
        project.send_order();
        let feat = project.branch_where(|it| it.pull_request.is_some()).await;
        project
            .until(|it| it.calls("gh pr list --state all --limit 100") > 4)
            .await;

        assert_eq!(feat.pull_request.unwrap().state, expected);
        assert_eq!(
            project.asks_about("--head feat") == 1,
            is_asked_once,
            "{state}"
        );
        assert_eq!(project.calls("gh repo view"), 1);
    }
}

#[tokio::test]
async fn a_branch_failing_to_answer_alone_keeps_its_run_and_is_the_only_one_said_to_be_old() {
    let pace = ServicePace {
        poll: Duration::from_millis(100),
        ..PACE
    };
    let mut project = Project::at_pace(pace);
    project.answers("circleci-feat", &json!([run("r1", "feat", "started", "")]));
    project.send_order();
    project.branch_where(|it| it.ci_run.is_some()).await;

    project.says(
        "circleci-feat-fails",
        r#"{"code":"server.error","message":"Unavailable"}"#,
    );
    let feat = project.branch_where(|it| it.read_problem.is_some()).await;

    assert_eq!(feat.ci_run.unwrap().id, "r1");
    let problem = feat.read_problem.unwrap();
    assert_eq!(problem.source, ServiceReadSource::CiRuns);
    assert_eq!(
        problem.failure,
        ServiceReadFailure::Said("Unavailable".to_owned())
    );
    assert!(problem.answer_age.is_some());
}

#[tokio::test]
async fn a_refusal_stands_between_reads_and_is_no_problem_to_report() {
    let pace = ServicePace {
        poll: Duration::from_millis(100),
        ..PACE
    };
    let mut project = Project::at_pace(pace);
    project.says("gh-list-fails", "no git remotes found");
    project.answers(
        "circleci-list",
        &json!([run("r1", "feat", "ended", "failed")]),
    );
    project.send_order();
    let services = project
        .services_where(|it| it.pull_requests.is_some() && it.ci_runs.is_some())
        .await;
    project
        .until(|it| it.calls("circleci run list --json --limit 50") > 4)
        .await;

    assert_eq!(
        services.pull_requests.unwrap().standing,
        ServiceStanding::NotHosted
    );
    assert_eq!(services.branches["feat"].read_problem, None);
    assert_eq!(project.calls("gh pr list"), 1);
}

#[tokio::test]
async fn a_repository_on_no_host_or_without_the_providers_file_is_never_asked_about() {
    let mut project = Project::new();
    git_in(
        &project.top,
        &["remote", "set-url", "origin", "/srv/git/app.git"],
    );
    std::fs::remove_dir_all(project.top.join(".circleci")).unwrap();
    project.send_order();

    let services = project
        .services_where(|it| it.pull_requests.is_some() && it.ci_runs.is_some())
        .await;

    assert_eq!(
        services.pull_requests.unwrap().standing,
        ServiceStanding::NotHosted
    );
    assert_eq!(
        services.ci_runs.unwrap().standing,
        ServiceStanding::NotConfigured
    );
    assert_eq!(project.calls("gh"), 0);
    assert_eq!(project.calls("circleci run"), 0);
}
