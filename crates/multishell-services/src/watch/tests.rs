mod ci_page_reads;
mod programs_run;
mod pull_request_page_reads;
mod reads_after_writes;
mod refreshed_login;
mod standing_in;
mod without_a_folder;

use multishell_core::model::settings::ServiceIntegration;
use multishell_daemon::test_support::LoneGitWatch;
use multishell_daemon::{GitStateEvent, GitWatchOrder, WatchedProject, WatchedWorktree};
use multishell_git::BranchUpstream;
use multishell_git::test_repository::{
    commit_file, git_in, logged_calls, mark_as_pushed, repository, scripted_git,
};
use multishell_test_support::scratch::write_script;
use serde_json::{Value, json};
use tempfile::TempDir;

use super::*;
use crate::checkouts::tests::GitHere;
use crate::github::tests::record;
use crate::test_support::tool_calls;
use crate::{
    BranchServices, CiRunStatus, PullRequestState, ServiceProject, ServiceReadFailure,
    ServiceReadSource, ServiceStanding, ServiceWorktree,
};

const PATIENCE: Duration = Duration::from_secs(20);
const NEVER: Duration = Duration::from_secs(3600);
const QUIET_SPELL: Duration = Duration::from_millis(700);

const PULL_REQUESTS_READ: &str = "gh pr list --state all --limit 100";
const RECENT_RUNS_READ: &str = "circleci run list --json --limit 50";
const REMOTES: &str = "remote -v";

/// Each call is logged, held while its tool `waits`, and answered from a file a test writes. A list
/// of checks exits 1, as `gh` does for a failing one.
const STUB: &str = r#"
here=${0%/*}; tool=${0##*/}
echo "$tool $*" >> "$here/calls"
pwd >> "$here/folders"
while [ -e "$here/$tool-waits" ] || [ -e "$here/$tool-$2-waits" ] || [ -e "$here/$tool-$3-waits" ]
do /bin/sleep 0.02; done
case "$1 $2" in
  "version ") /bin/cat "$here/circleci-version"; exit ;;
  "repo view") [ -e "$here/gh-repo-fails" ] && exit 1
    echo '{"nameWithOwner":"octocat/app"}'; exit ;;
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
answer="$answer${GH_TOKEN:+-$GH_TOKEN}"
if [ -e "$answer-fails" ]; then /bin/cat "$answer-fails" >&2; exit 1; fi
if [ -e "$answer" ]; then /bin/cat "$answer"; else echo '[]'; fi
exit $exit_code
"#;

const GIT_WHOSE_SCANS_CAN_FAIL: &str = r#"
case "$1" in for-each-ref) [ -e "${0%/*}/scans-fail" ] && exit 1 ;; esac
exec "$GIT" "$@"
"#;

const PACE: ServicePace = ServicePace {
    tick: Duration::from_millis(50),
    poll: NEVER,
    under_way: NEVER,
    activation: NEVER,
    settle: Duration::from_millis(50),
};

const READING_OFTEN: ServicePace = ServicePace {
    poll: Duration::from_millis(100),
    ..PACE
};

/// Its git watched and its services read, each scan passed on as the app does.
struct Project {
    scratch: TempDir,
    top: PathBuf,
    git: LoneGitWatch,
    services: ServiceWatchHandle,
    events: mpsc::Receiver<ServiceEvent>,
    order: ServiceOrder,
    login: watch::Sender<Arc<LoginEnvironment>>,
    writes: PullRequestWrites,
    told_tools: ToolAbilities,
}

impl Project {
    /// `feat` checked out and pushed to a hosted `origin`, with CircleCI's file.
    fn new() -> Project {
        Project::at_pace(PACE)
    }

    fn at_pace(pace: ServicePace) -> Project {
        let (scratch, top) = repository();
        git_in(&top, &["checkout", "-q", "-b", "feat"]);
        mark_as_pushed(&top, "feat", "https://github.com/octocat/app.git");
        std::fs::create_dir(top.join(".circleci")).unwrap();
        std::fs::write(top.join(".circleci/config.yml"), "").unwrap();
        let bin = scratch.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        for tool in ["gh", "circleci"] {
            write_script(STUB, &bin.join(tool)).unwrap();
        }
        std::fs::write(bin.join("circleci-version"), "circleci 1.11.0 (cee10697)\n").unwrap();
        let environment = Arc::new(LoginEnvironment::finding_tools_on(
            bin.display().to_string(),
        ));
        let login = watch::Sender::new(environment.clone());
        let git_folder = scratch.path().join("logging-git");
        std::fs::create_dir(&git_folder).unwrap();
        let git = scripted_git(&git_folder, GIT_WHOSE_SCANS_CAN_FAIL);
        let writes = PullRequestWrites::default();
        let setup = ServiceWatchSetup {
            environment: Some(login.subscribe()),
            pace,
            writes: writes.clone(),
        };
        let checkouts = Arc::new(GitHere::new(git.clone(), environment));
        let (sender, events) = mpsc::channel(64);
        let services = ServiceWatchHandle::start(Repositories::new(checkouts), sender, setup);
        let order = ServiceOrder {
            projects: vec![ServiceProject {
                place: MachineFolder {
                    host: None,
                    folder: top.clone(),
                },
                integrations: ServiceIntegration::ALL.to_vec(),
                worktrees: vec![ServiceWorktree {
                    folder: top.clone(),
                    branch: Some("feat".to_owned()),
                    is_in_view: true,
                }],
            }],
            is_frontmost: true,
            panel: None,
        };
        Project {
            scratch,
            top,
            git: watch_passing_scans_to(services.clone(), git),
            services,
            events,
            order,
            login,
            writes,
            told_tools: ToolAbilities::default(),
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

    fn release(&self, hold: &str) {
        std::fs::remove_file(self.bin().join(hold)).unwrap();
    }

    fn send_order(&self) {
        self.services.order(self.order.clone());
        self.git.order(git_order(&self.order));
    }

    fn calls(&self, start: &str) -> usize {
        let calls = tool_calls(&self.bin());
        calls.lines().filter(|it| it.starts_with(start)).count()
    }

    fn git_calls(&self, words: &str) -> usize {
        let log = logged_calls(&self.scratch.path().join("logging-git"));
        log.iter().filter(|it| it.contains(words)).count()
    }

    /// Past the lists, which every read asks, those of one branch.
    fn asks_about(&self, flag: &str) -> usize {
        let calls = tool_calls(&self.bin());
        calls.lines().filter(|it| it.contains(flag)).count()
    }

    async fn services_where(
        &mut self,
        holds: impl Fn(&ProjectServices) -> bool,
    ) -> ProjectServices {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let event = tokio::time::timeout_at(deadline, self.events.recv())
                .await
                .expect("the awaited services came in time")
                .expect("the watch kept running");
            match event {
                ServiceEvent::Services { services, .. } if holds(&services) => return services,
                ServiceEvent::Tools(tools) => self.told_tools = tools,
                _ => {}
            }
        }
    }

    async fn until_told_of_tools(&mut self, holds: impl Fn(ToolAbilities) -> bool) {
        let deadline = Instant::now() + PATIENCE;
        while !holds(self.told_tools) {
            let event = tokio::time::timeout_at(deadline, self.events.recv())
                .await
                .expect("the awaited tools came in time")
                .expect("the watch kept running");
            if let ServiceEvent::Tools(tools) = event {
                self.told_tools = tools;
            }
        }
    }

    async fn branch_where(&mut self, holds: impl Fn(&BranchServices) -> bool) -> BranchServices {
        let services = self
            .services_where(|services| services.branches.get("feat").is_some_and(&holds))
            .await;
        services.branches["feat"].clone()
    }

    async fn reading_through_its_tools(number: u64) -> Project {
        let mut project = Project::new();
        project.reads_through_its_tools(number).await;
        project
    }

    /// Pull request `number` from `gh` and failed run `r1` from `circleci`.
    async fn reads_through_its_tools(&mut self, number: u64) -> BranchServices {
        self.answers("gh-list", &json!([record(number, &json!({}))]));
        self.answers(
            "circleci-list",
            &json!([run("r1", "feat", "ended", "failed")]),
        );
        self.send_order();
        self.branch_where(|it| it.pull_request.is_some() && it.ci_run.is_some())
            .await
    }

    /// What `wanted` makes of the first event it takes.
    async fn awaited_page<T>(&mut self, wanted: impl Fn(ServiceEvent) -> Option<T>) -> T {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let event = tokio::time::timeout_at(deadline, self.events.recv())
                .await
                .expect("the awaited page came in time")
                .expect("the watch kept running");
            if let Some(found) = wanted(event) {
                return found;
            }
        }
    }

    async fn until(&mut self, holds: impl Fn(&Project) -> bool) {
        let deadline = Instant::now() + PATIENCE;
        while !holds(self) {
            assert!(
                Instant::now() < deadline,
                "the awaited calls never came, only:\n{}",
                tool_calls(&self.bin())
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
            while self.events.try_recv().is_ok() {}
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

fn watch_passing_scans_to(services: ServiceWatchHandle, git: PathBuf) -> LoneGitWatch {
    let (watch, mut events) = LoneGitWatch::with_git(git);
    tokio::spawn(async move {
        while let Some(event) = events.recv().await {
            if let GitStateEvent::ServiceBranches {
                project,
                branches,
                follows_fetch,
            } = event
            {
                services.scanned(project, branches, follows_fetch);
            }
        }
    });
    watch
}

fn git_order(order: &ServiceOrder) -> GitWatchOrder {
    let projects = order.projects.iter().map(|project| WatchedProject {
        folder: project.place.folder.clone(),
        default_branch_override: None,
        worktrees: project
            .worktrees
            .iter()
            .map(|it| WatchedWorktree {
                folder: it.folder.clone(),
                branch: it.branch.clone(),
                is_primary: true,
                is_wanted: true,
                ..WatchedWorktree::default()
            })
            .collect(),
    });
    GitWatchOrder {
        projects: projects.collect(),
        is_frontmost: order.is_frontmost,
        ..GitWatchOrder::default()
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

    let feat = project.reads_through_its_tools(7).await;

    assert_eq!(feat.pull_request.unwrap().number, 7);
    assert_eq!(feat.ci_run.unwrap().status, CiRunStatus::Failed);
    assert_eq!(feat.upstream.unwrap().branch, "feat");
    assert_eq!(feat.read_problem, None);
    assert_eq!(project.asks_about("--head"), 0);
}

#[tokio::test]
async fn a_remotes_login_is_on_no_command_line_a_tool_is_run_with() {
    let mut project = Project::new();
    let with_login = "https://me:s3cret@github.com/octocat/app.git";
    git_in(&project.top, &["remote", "set-url", "origin", with_login]);

    project.reads_through_its_tools(7).await;

    assert_eq!(
        project.calls("gh repo view https://github.com/octocat/app.git "),
        1
    );
    assert_eq!(project.asks_about("s3cret"), 0);
}

#[tokio::test]
async fn a_merged_pull_request_is_outgrown_once_its_branch_has_a_commit_past_its_head() {
    let mut project = Project::new();
    let head = git_in(&project.top, &["rev-parse", "HEAD"]);
    let merged = json!({"state": "MERGED", "headRefOid": head});
    project.answers("gh-list", &json!([record(7, &merged)]));
    project.send_order();
    let at_its_head = project.branch_where(|it| it.pull_request.is_some()).await;

    commit_file(&project.top, "more", "more");
    let past_it = project.branch_where(|it| it.is_pull_request_outgrown).await;

    assert!(!at_its_head.is_pull_request_outgrown);
    assert_eq!(past_it.pull_request.unwrap().number, 7);
}

#[tokio::test]
async fn a_commit_past_a_merged_pull_request_is_found_though_the_default_branch_is_not() {
    let mut project = Project::new();
    let head = git_in(&project.top, &["rev-parse", "HEAD"]);
    let merged = json!({"state": "MERGED", "headRefOid": head});
    project.answers("gh-list", &json!([record(7, &merged)]));
    let mut watched = git_order(&project.order);
    watched.projects[0].default_branch_override = Some("no-such-branch".to_owned());
    project.services.order(project.order.clone());
    project.git.order(watched);
    project.branch_where(|it| it.pull_request.is_some()).await;

    commit_file(&project.top, "more", "more");

    project.branch_where(|it| it.is_pull_request_outgrown).await;
}

#[tokio::test]
async fn a_commit_no_other_branch_holds_any_more_outgrows_a_merged_pull_request_at_the_next_read() {
    let mut project = Project::at_pace(READING_OFTEN);
    let head = git_in(&project.top, &["rev-parse", "HEAD"]);
    let merged = json!({"state": "MERGED", "headRefOid": head});
    project.answers("gh-list", &json!([record(7, &merged)]));
    commit_file(&project.top, "more", "more");
    let elsewhere = "refs/remotes/origin/child";
    git_in(&project.top, &["update-ref", elsewhere, "HEAD"]);
    project.send_order();
    let while_held = project.branch_where(|it| it.pull_request.is_some()).await;

    git_in(&project.top, &["update-ref", "-d", elsewhere]);

    project.branch_where(|it| it.is_pull_request_outgrown).await;
    assert!(!while_held.is_pull_request_outgrown);
}

#[tokio::test]
async fn an_installed_host_is_told_of_though_every_project_has_every_integration_off() {
    let mut project = Project::new();
    project.order.projects[0].integrations = Vec::new();
    project.send_order();

    let services = project.services_where(|_| true).await;
    project
        .until_told_of_tools(|it| it.is_pull_request_host_installed)
        .await;

    assert_eq!(
        (services.pull_request_host, services.ci_service),
        (None, None)
    );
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
    assert!(problem.answered_at.unwrap().elapsed().unwrap() < PATIENCE);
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
    project.until(|it| it.calls(PULL_REQUESTS_READ) == 1).await;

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
            project.until(|it| it.calls(PULL_REQUESTS_READ) == 2).await;
        }
        tokio::time::sleep(QUIET_SPELL).await;

        assert_eq!(project.calls(PULL_REQUESTS_READ), reads);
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

    project.release("circleci-waits");
    tokio::time::sleep(QUIET_SPELL).await;
    project.release("gh-waits");
    project.until(|it| it.calls("circleci run list") > 0).await;
    tokio::time::sleep(QUIET_SPELL).await;

    assert_eq!(project.calls(PULL_REQUESTS_READ), 1);
}

#[tokio::test]
async fn a_circleci_slow_to_say_its_version_is_asked_for_it_once() {
    let mut project = Project::new();
    project.says("circleci-waits", "");
    project.send_order();
    project.until(|it| it.calls("circleci version") > 0).await;

    tokio::time::sleep(PACE.tick * TICKS_PER_TOOL_SEARCH as u32 * 3).await;

    assert_eq!(project.calls("circleci version"), 1);
}

#[tokio::test]
async fn a_push_reads_the_services_again_before_their_pace() {
    let mut project = Project::new();
    project.send_order();
    project
        .services_where(|it| it.pull_request_host.is_some_and(|it| it.has_answered))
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
    project.until(|it| it.calls(PULL_REQUESTS_READ) == 1).await;
    tokio::time::sleep(QUIET_SPELL).await;

    project.git.note_fetch(project.top.clone());
    let scanning = project.git.read_branches(project.top.clone());
    scanning.await.unwrap();

    project.until(|it| it.calls(PULL_REQUESTS_READ) == 2).await;
}

#[tokio::test]
async fn an_integration_turned_off_drops_what_it_read_and_turned_on_reads_at_once() {
    let mut project = Project::reading_through_its_tools(7).await;

    project.order.projects[0].integrations = vec![ServiceIntegration::CircleCi];
    project.send_order();
    let off = project
        .services_where(|it| it.pull_request_host.is_none())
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
async fn a_read_begun_before_an_integration_went_and_came_back_brings_back_nothing_it_kept() {
    let mut project = Project::new();
    project.answers("gh-list", &json!([record(7, &json!({}))]));
    project.send_order();
    project.branch_where(|it| it.pull_request.is_some()).await;
    project.says("gh-waits", "");
    project.says("gh-list-fails", "error connecting to api.github.com");
    project.push_a_commit();
    project.until(|it| it.calls(PULL_REQUESTS_READ) == 2).await;

    for integrations in [vec![], ServiceIntegration::ALL.to_vec()] {
        project.order.projects[0].integrations = integrations;
        project.send_order();
    }
    project
        .services_where(|it| it.pull_request_host.is_none())
        .await;
    project.release("gh-waits");
    let feat = project.branch_where(|it| it.read_problem.is_some()).await;

    assert_eq!(feat.pull_request, None);
}

#[tokio::test]
async fn a_read_for_a_project_taken_away_brings_nothing_to_one_added_again_at_its_folder() {
    let mut project = Project::new();
    project.answers("gh-list", &json!([record(7, &json!({}))]));
    project.send_order();
    project.branch_where(|it| it.pull_request.is_some()).await;
    let projects = std::mem::take(&mut project.order.projects);
    project.send_order();
    project.says("gh-list-waits", "");
    let asked = project.calls("gh pr list");
    project.order.projects = projects.clone();
    project.send_order();
    project.until(|it| it.calls("gh pr list") > asked).await;

    project.order.projects.clear();
    project.send_order();
    let asked = project.calls("circleci run list");
    project.order.projects = projects;
    project.order.projects[0].integrations = vec![ServiceIntegration::CircleCi];
    project.send_order();
    project
        .until(|it| it.calls("circleci run list") > asked)
        .await;
    project.release("gh-list-waits");

    let deadline = Instant::now() + QUIET_SPELL;
    while let Ok(Some(event)) = tokio::time::timeout_at(deadline, project.events.recv()).await {
        if let ServiceEvent::Services { services, .. } = event {
            assert_eq!(services.pull_request_host, None);
        }
    }
}

#[tokio::test]
async fn one_integration_turned_off_during_a_read_has_the_other_read_again_at_once() {
    let mut project = Project::new();
    project.answers("gh-list", &json!([record(7, &json!({}))]));
    project.says("circleci-list-waits", "");
    project.send_order();
    project.until(|it| it.calls("circleci run list") == 1).await;

    project.order.projects[0].integrations = vec![ServiceIntegration::GitHub];
    project.send_order();
    project.release("circleci-list-waits");

    project.branch_where(|it| it.pull_request.is_some()).await;
}

#[tokio::test]
async fn an_integration_turned_off_during_a_read_behind_another_app_leaves_the_next_for_the_return()
{
    let mut project = Project::new();
    project.says("gh-waits", "");
    project.send_order();
    project.until(|it| it.calls("gh pr list") == 1).await;

    project.order.projects[0].integrations = vec![ServiceIntegration::GitHub];
    project.order.is_frontmost = false;
    project.send_order();
    project.release("gh-waits");
    tokio::time::sleep(QUIET_SPELL).await;
    let asked_behind = project.calls(PULL_REQUESTS_READ);
    project.order.is_frontmost = true;
    project.send_order();

    project.until(|it| it.calls(PULL_REQUESTS_READ) == 2).await;
    assert_eq!(asked_behind, 1);
}

#[tokio::test]
async fn a_circleci_from_before_the_run_commands_is_never_asked_for_runs() {
    let mut project = Project::new();
    project.says("circleci-version", "0.1.31425+7ba21d2\n");
    project.send_order();
    let services = project
        .services_where(|it| it.pull_request_host.is_some_and(|it| it.has_answered))
        .await;
    tokio::time::sleep(QUIET_SPELL).await;
    while let Ok(event) = project.events.try_recv() {
        if let ServiceEvent::Tools(tools) = event {
            project.told_tools = tools;
        }
    }

    assert_eq!(services.ci_service, None);
    assert!(!project.told_tools.can_read_ci_runs);
    assert_eq!(project.calls("circleci run"), 0);
}

#[tokio::test]
async fn a_circleci_upgraded_where_it_was_is_read_through_on_the_return() {
    let mut project = Project::new();
    project.says("circleci-version", "0.1.31425+7ba21d2\n");
    project.send_order();
    project
        .services_where(|it| it.pull_request_host.is_some_and(|it| it.has_answered))
        .await;
    tokio::time::sleep(QUIET_SPELL).await;

    project.order.is_frontmost = false;
    project.send_order();
    project.says("circleci-version", "circleci 1.11.0 (cee10697)\n");
    project.order.is_frontmost = true;
    project.send_order();

    project.until_told_of_tools(|it| it.can_read_ci_runs).await;
}

#[tokio::test]
async fn a_circleci_able_to_read_is_told_of_though_every_integration_is_off_until_it_is_gone() {
    let mut project = Project::new();
    project.order.projects[0].integrations = Vec::new();
    project.send_order();
    project.until_told_of_tools(|it| it.can_read_ci_runs).await;
    let asked = project.calls("circleci run");

    project.order.is_frontmost = false;
    project.send_order();
    std::fs::remove_file(project.bin().join("circleci")).unwrap();
    project.order.is_frontmost = true;
    project.send_order();
    project.until_told_of_tools(|it| !it.can_read_ci_runs).await;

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
        .services_where(|it| it.ci_service.is_some_and(|runs| runs.has_answered))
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
            project.until(|it| it.calls(RECENT_RUNS_READ) > 3).await;
        } else {
            tokio::time::sleep(QUIET_SPELL).await;
            assert_eq!(project.calls(RECENT_RUNS_READ), 1);
        }
    }
}

#[tokio::test]
async fn a_branch_the_list_left_out_is_asked_alone_once_and_one_still_open_every_read() {
    for (state, expected, is_asked_once) in [
        ("MERGED", PullRequestState::Merged, true),
        ("OPEN", PullRequestState::Open, false),
    ] {
        let mut project = Project::at_pace(READING_OFTEN);
        project.answers("gh-feat", &json!([record(3, &json!({"state": state}))]));
        project.send_order();
        let feat = project.branch_where(|it| it.pull_request.is_some()).await;
        project.until(|it| it.calls(PULL_REQUESTS_READ) > 4).await;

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
    let mut project = Project::at_pace(READING_OFTEN);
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
    assert!(problem.answered_at.is_some());
}

#[tokio::test]
async fn a_branch_its_remote_deleted_drops_the_run_it_was_asked_for_and_is_asked_no_more() {
    let mut project = Project::at_pace(READING_OFTEN);
    project.answers("circleci-feat", &json!([run("r1", "feat", "started", "")]));
    project.send_order();
    project.branch_where(|it| it.ci_run.is_some()).await;

    git_in(
        &project.top,
        &["update-ref", "-d", "refs/remotes/origin/feat"],
    );
    project.branch_where(|it| it.ci_run.is_none()).await;

    let asked_alone = project.asks_about("--branch feat");
    let listed = project.calls(RECENT_RUNS_READ);
    project
        .until(|it| it.calls(RECENT_RUNS_READ) > listed + 2)
        .await;
    assert_eq!(project.asks_about("--branch feat"), asked_alone);
}

#[tokio::test]
async fn a_remote_whose_repository_could_not_be_asked_for_is_not_asked_again_at_every_read() {
    let mut project = Project::at_pace(READING_OFTEN);
    project.says("gh-repo-fails", "");
    project.answers("gh-list", &json!([record(7, &json!({}))]));
    project.send_order();
    let feat = project.branch_where(|it| it.pull_request.is_some()).await;

    project.until(|it| it.calls(PULL_REQUESTS_READ) > 4).await;

    assert_eq!(project.calls("gh repo view"), 1);
    assert_eq!(feat.read_problem, None);
}

#[tokio::test]
async fn a_refusal_stands_between_reads_and_is_no_problem_to_report() {
    let mut project = Project::at_pace(READING_OFTEN);
    project.says("gh-list-fails", "no git remotes found");
    project.answers(
        "circleci-list",
        &json!([run("r1", "feat", "ended", "failed")]),
    );
    project.send_order();
    let services = project
        .services_where(|it| it.pull_request_host.is_some() && it.ci_service.is_some())
        .await;
    project.until(|it| it.calls(RECENT_RUNS_READ) > 4).await;

    assert_eq!(
        services.pull_request_host.unwrap().standing,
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
        .services_where(|it| it.pull_request_host.is_some() && it.ci_service.is_some())
        .await;

    assert_eq!(
        services.pull_request_host.unwrap().standing,
        ServiceStanding::NotHosted
    );
    assert_eq!(
        services.ci_service.unwrap().standing,
        ServiceStanding::NotConfigured
    );
    assert_eq!(project.calls("gh"), 0);
    assert_eq!(project.calls("circleci run"), 0);
}

#[tokio::test]
async fn installed_tools_are_told_of_while_a_projects_first_scan_has_yet_to_come() {
    let mut project = Project::new();
    project.services.order(project.order.clone());

    project
        .until_told_of_tools(|it| it.is_pull_request_host_installed && it.can_read_ci_runs)
        .await;
}
