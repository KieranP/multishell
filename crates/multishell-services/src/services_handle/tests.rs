use std::collections::HashMap;
use std::time::Duration;

use multishell_core::model::settings::ServiceIntegration;
use multishell_daemon::{DaemonSetup, start_in_process};
use multishell_git::test_repository::{git_in, repository};
use multishell_test_support::scratch::{scratch_dir, write_script};
use multishell_test_support::wait::poll_until_async;
use tempfile::TempDir;

use super::*;
use crate::service_order::{ServiceProject, ServiceWorktree};

const PATIENCE: Duration = Duration::from_secs(20);
const HOST: &str = "build-box";
const PAGE: &str = "https://github.com/octocat/app/pull/7";

/// Each call a line of `calls`: the folder it ran in, then its words.
const GH: &str = r#"
echo "$PWD $*" >> "${0%/*}/calls"
echo '[]'
"#;

struct Machine {
    bin: TempDir,
    handle: ServicesHandle,
    events: mpsc::Receiver<ServiceEvent>,
}

impl Machine {
    fn with_gh() -> Machine {
        let bin = scratch_dir("services-handle");
        write_script(GH, &bin.path().join("gh")).unwrap();
        let path = bin.path().display().to_string();
        let environment = LoginEnvironment {
            shell: PathBuf::from("/bin/sh"),
            variables: HashMap::from([("PATH".to_owned(), path)]),
            fallback_reason: None,
        };
        let (handle, events) =
            ServicesHandle::start_with(Some(Arc::new(environment)), Handle::current());
        Machine {
            bin,
            handle,
            events,
        }
    }

    fn calls(&self) -> String {
        std::fs::read_to_string(self.bin.path().join("calls")).unwrap_or_default()
    }

    fn has_listed(&self) -> bool {
        self.calls().contains("pr list")
    }

    async fn services_come(&mut self) -> bool {
        let event = tokio::time::timeout(PATIENCE, self.events.recv()).await;
        matches!(event, Ok(Some(ServiceEvent::Services { .. })))
    }

    async fn lists_in_time(&self) -> bool {
        poll_until_async(PATIENCE, || self.has_listed()).await
    }
}

fn on_the_host(folder: PathBuf) -> MachineFolder {
    MachineFolder {
        host: Some(HOST.to_owned()),
        folder,
    }
}

fn stand_in() -> ServiceStandIn {
    ServiceStandIn::parse("{}").unwrap()
}

#[tokio::test]
async fn a_merge_on_another_machine_runs_this_machines_gh_where_no_repository_is() {
    let machine = Machine::with_gh();
    let project = on_the_host(PathBuf::from("/srv/app"));

    let write = PullRequestWrite::CancelAutoMerge;
    let writing = machine
        .handle
        .write_to_pull_request(project, PAGE.to_owned(), write);
    let end = writing.await;

    assert!(matches!(end, PullRequestWriteEnd::Accepted(_)), "{end:?}");
    assert_eq!(
        machine.calls(),
        format!("/ pr merge {PAGE} --disable-auto\n")
    );
}

#[tokio::test]
async fn a_merge_nobody_waits_for_is_still_sent() {
    let machine = Machine::with_gh();
    let project = on_the_host(PathBuf::from("/srv/app"));

    let write = PullRequestWrite::CancelAutoMerge;
    drop(
        machine
            .handle
            .write_to_pull_request(project, PAGE.to_owned(), write),
    );

    assert!(poll_until_async(PATIENCE, || !machine.calls().is_empty()).await);
}

#[tokio::test]
async fn a_write_whose_task_died_carries_a_number_the_next_list_read_reaches() {
    let bin = scratch_dir("services-handle");
    let gh = format!("{GH}/bin/sleep 5\n");
    write_script(&gh, &bin.path().join("gh")).unwrap();
    let environment = LoginEnvironment {
        shell: PathBuf::from("/bin/sh"),
        variables: HashMap::from([("PATH".to_owned(), bin.path().display().to_string())]),
        fallback_reason: None,
    };
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (handle, _events) =
        ServicesHandle::start_with(Some(Arc::new(environment)), runtime.handle().clone());
    let project = on_the_host(PathBuf::from("/srv/app"));
    let folder = project.folder.clone();
    let write = PullRequestWrite::CancelAutoMerge;
    let writing = handle.write_to_pull_request(project, PAGE.to_owned(), write);
    assert!(poll_until_async(PATIENCE, || bin.path().join("calls").exists()).await);

    runtime.shutdown_background();
    let end = tokio::time::timeout(PATIENCE, writing).await.unwrap();

    let reached = handle.writes.shown_by_read_begun_now(&folder).unwrap();
    assert_eq!(end, PullRequestWriteEnd::Unanswered(reached));
}

#[tokio::test]
async fn while_stood_in_for_no_request_starts_a_tool_and_once_cleared_they_do() {
    let machine = Machine::with_gh();
    let options = async || {
        let project = on_the_host(PathBuf::from("/srv/app"));
        let reading = machine.handle.read_merge_options(project, PAGE.to_owned());
        reading.await
    };

    machine.handle.stand_in(Some(stand_in())).await;
    let refused = options().await;
    let statuses = machine.handle.tool_statuses().await;
    let calls_while_set = machine.calls();
    let is_set = machine.handle.is_stood_in_for();
    machine.handle.stand_in(None).await;
    options().await.unwrap_err();

    assert!(
        matches!(&refused, Err(ServiceReadFailure::Said(said)) if said.contains("stand-in")),
        "{refused:?}"
    );
    assert_eq!(statuses, stand_in_statuses());
    assert_eq!(calls_while_set, "");
    assert!(is_set && !machine.handle.is_stood_in_for());
    assert_ne!(machine.calls(), "");
}

#[tokio::test]
async fn a_project_is_asked_about_by_what_the_daemon_of_its_host_says_of_its_checkout() {
    let mut machine = Machine::with_gh();
    let (_scratch, top) = repository();
    let origin = "https://github.com/octocat/app.git";
    git_in(&top, &["remote", "add", "origin", origin]);
    let daemon = start_in_process(DaemonSetup::default()).await.unwrap();
    machine.handle.order(ServiceOrder {
        projects: vec![ServiceProject {
            place: on_the_host(top.clone()),
            integrations: vec![ServiceIntegration::GitHub],
            worktrees: vec![ServiceWorktree {
                folder: top.clone(),
                branch: Some("main".to_owned()),
                is_in_view: true,
            }],
        }],
        is_frontmost: true,
        panel: None,
    });

    machine.handle.scanned(top.clone(), None, false);
    assert!(machine.services_come().await);
    tokio::time::sleep(Duration::from_millis(500)).await;
    let has_listed_with_no_host = machine.has_listed();
    machine
        .handle
        .host_connected(Some(HOST.to_owned()), daemon.client.clone());
    machine.handle.scanned(top, None, true);

    assert!(!has_listed_with_no_host);
    assert!(machine.lists_in_time().await);
    let calls = machine.calls();
    assert!(calls.contains("--repo github.com/octocat/app"), "{calls}");
    assert!(calls.lines().all(|it| it.starts_with("/ ")), "{calls}");
}

#[tokio::test]
async fn no_page_is_looked_for_where_a_host_went_before_it_said_what_repository_it_has() {
    let machine = Machine::with_gh();
    let page = ServiceWebPage::NewPullRequest {
        head: "feat".to_owned(),
        head_owner: None,
        base: "main".to_owned(),
    };
    let folder = PathBuf::from("/srv/app");

    let of_a_host_away = machine
        .handle
        .find_web_page(folder.clone(), on_the_host(folder), page)
        .await;

    assert_eq!(of_a_host_away, Err(ServiceReadFailure::NotRun));
    assert_eq!(machine.calls(), "");
}
