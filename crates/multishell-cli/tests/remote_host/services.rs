//! A project on a host, its pull request read from this machine by what the
//! host's own daemon says of the checkout there.

use std::path::{Path, PathBuf};

use multishell_core::model::settings::ServiceIntegration;
use multishell_daemon::{
    Client, GitStateEvent, GitWatchOrder, HostStatus, WatchedProject, WatchedWorktree,
    keep_connected,
};
use multishell_git::test_repository::{git_in, repository};
use multishell_services::{
    BranchServices, MachineFolder, ServiceEvent, ServiceOrder, ServiceProject, ServiceStandIn,
    ServiceWorktree, ServicesHandle,
};
use tokio::runtime::Handle;
use tokio::sync::mpsc::Receiver;
use tokio::time::timeout;

use crate::fake_host::*;

/// The app's part: each order sent, and each scan the host tells of passed on.
struct App {
    services: ServicesHandle,
    events: Receiver<ServiceEvent>,
    top: PathBuf,
}

impl App {
    fn asking_of(top: &Path) -> App {
        let (services, events) = ServicesHandle::start_finding_no_tool(Handle::current());
        services.order(ServiceOrder {
            projects: vec![ServiceProject {
                place: MachineFolder {
                    host: Some("build-box".to_owned()),
                    folder: top.to_path_buf(),
                },
                integrations: vec![ServiceIntegration::GitHub],
                worktrees: vec![ServiceWorktree {
                    folder: top.to_path_buf(),
                    branch: Some("feat".to_owned()),
                    is_in_view: true,
                }],
            }],
            is_frontmost: true,
            panel: None,
        });
        App {
            services,
            events,
            top: top.to_path_buf(),
        }
    }

    fn connected_to(&self, client: &Client) {
        let host = Some("build-box".to_owned());
        self.services.host_connected(host, client.clone());
        let mut scans = client.git_state_events();
        client.watch_git(GitWatchOrder {
            projects: vec![WatchedProject {
                folder: self.top.clone(),
                worktrees: vec![WatchedWorktree {
                    folder: self.top.clone(),
                    branch: Some("feat".to_owned()),
                    is_primary: true,
                    is_wanted: true,
                    ..WatchedWorktree::default()
                }],
                ..WatchedProject::default()
            }],
            is_frontmost: true,
            ..GitWatchOrder::default()
        });
        let services = self.services.clone();
        tokio::spawn(async move {
            while let Some(event) = scans.recv().await {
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
    }

    /// From the call on; ends once what is in view was read again.
    fn answers_with(&self, number: u64) -> impl Future<Output = ()> + use<> {
        let stand_in = format!(
            r#"{{"pullRequests": [{{
                "number": {number}, "title": "Stood in", "state": "open", "headBranch": "feat",
                "headCommit": "abc123", "headRepository": "octocat/app"
            }}]}}"#
        );
        let stand_in = ServiceStandIn::parse(&stand_in).unwrap();
        let reading = self.services.stand_in(Some(stand_in));
        async move {
            timeout(PATIENCE, reading)
                .await
                .expect("the projects in view were never read again");
        }
    }

    async fn feat_where(&mut self, holds: impl Fn(&BranchServices) -> bool) -> BranchServices {
        timeout(PATIENCE, async {
            loop {
                let event = self.events.recv().await.expect("the services went on");
                if let ServiceEvent::Services { mut services, .. } = event
                    && let Some(feat) = services.branches.remove("feat")
                    && holds(&feat)
                {
                    return feat;
                }
            }
        })
        .await
        .expect("the awaited reading never came")
    }
}

fn number(feat: &BranchServices) -> Option<u64> {
    feat.pull_request.as_ref().map(|it| it.number)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_goes_on_being_read_while_its_host_is_away_and_its_branches_once_it_is_back() {
    let fake = FakeHost::new();
    let (_scratch, top) = repository();
    let origin = "https://github.com/octocat/app.git";
    git_in(&top, &["remote", "add", "origin", origin]);
    git_in(&top, &["checkout", "-q", "-b", "feat"]);
    git_in(&top, &["config", "branch.feat.remote", "origin"]);
    git_in(&top, &["config", "branch.feat.merge", "refs/heads/feat"]);
    git_in(&top, &["update-ref", "refs/remotes/origin/feat", "HEAD"]);
    let mut app = App::asking_of(&top);
    let standing_in = app.answers_with(7);

    let mut link = keep_connected(fake.host(this_build()));
    let first = connected(&mut link.status, &mut Vec::new()).await;
    app.connected_to(&first);
    standing_in.await;
    app.feat_where(|it| number(it) == Some(7)).await;

    fake.go_away(&first).await;
    unreachable_reason(&mut link.status).await;
    git_in(&top, &["commit", "-q", "--allow-empty", "-m", "while away"]);
    let committed = git_in(&top, &["rev-parse", "HEAD"]);
    app.answers_with(8).await;
    let while_away = app.feat_where(|it| number(it) == Some(8)).await;
    assert!(matches!(
        &*link.status.borrow(),
        HostStatus::Connecting | HostStatus::Unreachable(_)
    ));

    fake.come_back();
    let second = connected(&mut link.status, &mut Vec::new()).await;
    app.connected_to(&second);
    let once_back = app
        .feat_where(|it| it.local_tip.as_ref() == Some(&committed))
        .await;

    assert_ne!(while_away.local_tip.as_ref(), Some(&committed));
    assert_eq!(number(&once_back), Some(8));
    stop_daemon(&second).await;
}
