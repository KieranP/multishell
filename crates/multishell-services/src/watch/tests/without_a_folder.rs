use std::sync::atomic::{AtomicBool, Ordering};

use multishell_daemon::{
    GitHubCandidate, GitHubRepository, RemoteRepository, RepositoryFacts, RepositoryQuestion,
};

use super::*;
use crate::checkouts::{Answering, Checkouts, RepositoryAnswer};
use crate::stand_in::ServiceStandIn;

const FOLDER: &str = "/srv/of/another/machine/app";

/// Another machine's, which is away once `is_away`.
#[derive(Default)]
struct OnAHost {
    is_away: AtomicBool,
}

impl Checkouts for OnAHost {
    fn is_away(&self, _host: Option<&str>) -> bool {
        self.is_away.load(Ordering::SeqCst)
    }

    fn repository(
        &self,
        host: Option<&str>,
        _question: RepositoryQuestion,
    ) -> Answering<RepositoryAnswer> {
        let answer = match self.is_away(host) {
            true => RepositoryAnswer::NoAnswer,
            false => RepositoryAnswer::Facts(Box::new(facts())),
        };
        Box::pin(async { answer })
    }

    fn has_changes_past_head(
        &self,
        host: Option<&str>,
        _project: PathBuf,
        _asked: ChangesPastHead,
    ) -> Answering<Option<bool>> {
        let answer = (!self.is_away(host)).then_some(true);
        Box::pin(async move { answer })
    }
}

fn facts() -> RepositoryFacts {
    let url = "https://github.com/octocat/app.git";
    let repository = GitHubRepository {
        host: "github.com".to_owned(),
        repository: RemoteRepository::from_remote_url(url).unwrap(),
    };
    RepositoryFacts {
        remotes: Some(vec![multishell_git::GitRemote {
            name: "origin".to_owned(),
            url: url.to_owned(),
            push_url: None,
        }]),
        github: Some(vec![GitHubCandidate {
            repository,
            is_set_default: false,
        }]),
        circleci_slug: Ok("gh/octocat/app".to_owned()),
        has_circleci_configuration: true,
    }
}

struct RemoteProject {
    /// Its tools, events and order; its own watches hear nothing.
    local: Project,
    host: Arc<OnAHost>,
    services: ServiceWatchHandle,
}

impl RemoteProject {
    fn at_pace(pace: ServicePace) -> RemoteProject {
        let mut local = Project::at_pace(pace);
        let (sender, events) = mpsc::channel(64);
        local.events = events;
        let project = &mut local.order.projects[0];
        project.place = MachineFolder {
            host: Some("build-box".to_owned()),
            folder: PathBuf::from(FOLDER),
        };
        project.worktrees[0].folder = PathBuf::from(FOLDER);
        local.answers("gh-list", &json!([record(7, &json!({}))]));
        local.answers(
            "circleci-list",
            &json!([run("r1", "feat", "ended", "failed")]),
        );
        let host = Arc::new(OnAHost::default());
        let setup = ServiceWatchSetup {
            environment: Some(local.login.subscribe()),
            pace,
            writes: local.writes.clone(),
        };
        RemoteProject {
            services: ServiceWatchHandle::start(Repositories::new(host.clone()), sender, setup),
            local,
            host,
        }
    }

    fn send_order(&self) {
        self.services.order(self.local.order.clone());
    }

    fn scanned(&self) {
        let upstream = BranchUpstream {
            remote: "origin".to_owned(),
            branch: "feat".to_owned(),
            tip: Some("abc1234".to_owned()),
        };
        let branches = CheckedOutBranches {
            trunk: "main".to_owned(),
            upstreams: HashMap::from([("feat".to_owned(), upstream)]),
            tips: HashMap::from([("feat".to_owned(), "abc1234".to_owned())]),
        };
        self.services
            .scanned(PathBuf::from(FOLDER), Some(branches), false);
    }

    fn stand_in(&self, stand_in: Arc<ServiceStandIn>) -> oneshot::Receiver<()> {
        let (reply, answer) = oneshot::channel();
        self.services.stand_in(Some(stand_in), reply);
        answer
    }

    fn go_away(&self) {
        self.host.is_away.store(true, Ordering::SeqCst);
    }

    async fn pull_request_is(&mut self, number: u64) {
        let is_shown = |it: &BranchServices| {
            it.pull_request
                .as_ref()
                .is_some_and(|it| it.number == number)
        };
        self.local.branch_where(is_shown).await;
    }
}

const READ_OFTEN: ServicePace = ServicePace {
    poll: Duration::from_millis(100),
    ..PACE
};

#[tokio::test]
async fn a_project_with_no_folder_here_is_read_and_each_page_with_the_tools_run_elsewhere() {
    let mut project = RemoteProject::at_pace(PACE);
    let page = |page| ServicePanel {
        worktree: PathBuf::from(FOLDER),
        page: Some(page),
        opened_runs: Vec::new(),
    };
    project.local.order.panel = Some(page(ServicePage::PullRequest));
    project.send_order();
    project.scanned();

    let feat = project
        .local
        .branch_where(|it| it.pull_request.is_some() && it.ci_run.is_some())
        .await;
    project.local.until(|it| it.calls("gh pr checks") > 0).await;
    project.local.order.panel = Some(page(ServicePage::CiRuns));
    project.send_order();
    project
        .local
        .until(|it| it.calls("circleci run get") > 0)
        .await;

    assert_eq!(feat.read_problem, None);
    assert_eq!(feat.ci_run_problem, None);
    let folders = std::fs::read_to_string(project.local.bin().join("folders")).unwrap();
    assert!(folders.lines().all(|it| it == "/"), "{folders}");
}

#[tokio::test]
async fn a_project_is_still_read_while_its_host_is_away() {
    let mut project = RemoteProject::at_pace(READ_OFTEN);
    project.send_order();
    project.scanned();
    project.pull_request_is(7).await;

    project.go_away();
    project
        .local
        .answers("gh-list", &json!([record(8, &json!({}))]));

    project.pull_request_is(8).await;
}

#[tokio::test]
async fn a_return_to_the_front_waits_for_no_scan_of_a_host_that_is_away() {
    let mut project = RemoteProject::at_pace(ServicePace {
        activation: Duration::ZERO,
        ..PACE
    });
    project.send_order();
    project.scanned();
    let has_ended_both_reads = |it: &BranchServices| it.ci_run.is_some();
    project.local.branch_where(has_ended_both_reads).await;

    project.go_away();
    project
        .local
        .answers("gh-list", &json!([record(8, &json!({}))]));
    for is_frontmost in [false, true] {
        project.local.order.is_frontmost = is_frontmost;
        project.send_order();
    }

    project.pull_request_is(8).await;
}

#[tokio::test]
async fn nothing_is_asked_of_a_project_whose_host_went_before_it_said_what_repository_it_is() {
    let project = RemoteProject::at_pace(READ_OFTEN);
    project.go_away();
    project.send_order();
    project.scanned();

    tokio::time::sleep(QUIET_SPELL).await;

    assert_eq!(project.local.calls("gh"), 0);
    assert_eq!(project.local.calls("circleci run"), 0);
}

#[tokio::test]
async fn a_change_of_tools_waits_for_no_scan_of_a_host_that_is_away() {
    let project = RemoteProject::at_pace(PACE);
    project.go_away();
    project.send_order();

    let stand_in = Arc::new(ServiceStandIn::parse("{}").unwrap());
    let changed = project.stand_in(stand_in);

    assert!(tokio::time::timeout(PATIENCE, changed).await.is_ok());
}
