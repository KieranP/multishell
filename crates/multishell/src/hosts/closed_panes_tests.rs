//! The shells a host is left with once their panes are closed here, over a real daemon.

use std::path::PathBuf;
use std::time::Duration;

use gpui::{Context, Focusable, TestAppContext, Window, WindowHandle};
use multishell_core::model::project::ProjectId;
use multishell_core::model::settings::ProjectSettings;
use multishell_core::model::tabs::TerminalTab;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_core::shared::id::PaneId;
use multishell_core::store::{StateFile, WorkspaceStore};
use multishell_daemon::control::wire_uuid;
use multishell_daemon::test_support::{LinkedDaemon, launch_in};
use multishell_daemon::{HostStatus, SessionLaunch};
use multishell_test_support::scratch::{scratch_dir, write_script};
use multishell_test_support::wait::poll_until;
use tokio::runtime::Runtime;
use tokio::sync::watch;
use uuid::Uuid;

use super::letting_go::LET_GO_AFTER;
use super::{Hosts, daemon_runtime, hosts_owed_closes};
use crate::projects;
use crate::test_support::scratch_project::{HOST, git};
use crate::workspace::Workspace;
use crate::workspace::tests::show_window_in;
use crate::workspace_state::{change, save_at_quit_for_test, saved_workspace, set_store_for_test};

const PATIENCE: Duration = Duration::from_secs(20);

/// A project on `HOST`, whose shells write their pane's id to `started`.
struct OnHost {
    folder: tempfile::TempDir,
    repository: ProjectId,
    shell: PathBuf,
    started: PathBuf,
    runtime: Runtime,
    daemon: LinkedDaemon,
}

/// One run of the app, with the host connected only once it is told to be.
struct Run {
    cx: TestAppContext,
    status: watch::Sender<HostStatus>,
    window: WindowHandle<Workspace>,
}

impl OnHost {
    fn new() -> OnHost {
        let folder = scratch_dir("closed-panes");
        let root = folder.path();
        let repository = root.join("repo");
        std::fs::create_dir(&repository).unwrap();
        git(&repository, &["init", "-q", "-b", "main"]);
        git(&repository, &["commit", "-q", "--allow-empty", "-m", "a"]);
        let (shell, started) = (root.join("shell"), root.join("started"));
        let script = format!(
            "echo \"$MULTISHELL_PANE_ID\" >> '{}'\nexec cat",
            started.display()
        );
        write_script(&script, &shell).unwrap();
        let runtime = daemon_runtime().unwrap();
        let daemon = runtime.block_on(LinkedDaemon::connect());
        OnHost {
            folder,
            repository: ProjectId::new(&repository),
            shell,
            started,
            runtime,
            daemon,
        }
    }

    fn state_file(&self) -> StateFile {
        StateFile::new(self.folder.path().join("state.json"))
    }

    fn store_with_a_tab(&self) -> (WorkspaceStore, TerminalTab) {
        let (mut store, _) = WorkspaceStore::restored_from(self.state_file());
        store.add_project(&self.repository, Some(HOST));
        let shell = self.shell.display().to_string();
        let settings = ProjectSettings::default().with_named_setting("defaultShell", &shell);
        store.set_project_settings(&self.repository, settings.unwrap());
        let main = Worktree::new(&self.repository, self.repository.clone(), "abc".to_owned());
        store.replace_worktrees(vec![main], &self.repository, &Default::default());
        let tab = store
            .open_tab(&WorktreeId::new(&self.repository), None, None)
            .unwrap();
        (store, tab)
    }

    fn run_app_over(&self, store: WorkspaceStore) -> Run {
        let mut cx = TestAppContext::single();
        cx.executor().allow_parking();
        let (status, following) = watch::channel(HostStatus::Connecting);
        cx.update(|cx| {
            set_store_for_test(store, cx);
            Hosts::start_for_test(cx);
            Hosts::follow_for_test(HOST, following, cx);
        });
        let window = show_window_in(&mut cx);
        cx.run_until_parked();
        Run { cx, status, window }
    }

    fn leave_a_shell_running_in(&self, tab: &TerminalTab) {
        let launch = SessionLaunch {
            pane: tab.focused_session_id.uuid(),
            shell: Some(self.shell.clone()),
            ..launch_in(&self.repository)
        };
        let opening = self.daemon.client.open_session(launch);
        self.runtime.block_on(opening).unwrap();
        assert!(self.daemon.has_running_program());
    }

    fn has_started(&self, pane: Uuid) -> bool {
        let started = std::fs::read_to_string(&self.started).unwrap_or_default();
        let started = started.to_uppercase();
        started.contains(&wire_uuid::text(pane))
    }

    fn host_comes_back(&mut self, run: &Run) {
        self.daemon = self.runtime.block_on(self.daemon.connect_again());
        run.connect(&self.daemon);
    }

    /// Its shells and daemon went with the reboot; a new daemon answers.
    fn reboot(&mut self, run: &mut Run) {
        self.lose_link(run);
        std::fs::remove_file(&self.started).unwrap();
        self.daemon = self.runtime.block_on(LinkedDaemon::connect());
        run.connect(&self.daemon);
    }

    fn lose_link(&self, run: &mut Run) {
        self.runtime.block_on(self.daemon.cut_link());
        run.status.send_replace(HostStatus::Connecting);
        run.cx.run_until_parked();
    }

    fn is_left_with_no_shell(&self, run: &mut Run) -> bool {
        run.waits_until(|_| !self.daemon.has_running_program())
    }
}

impl Run {
    fn connect(&self, daemon: &LinkedDaemon) {
        let connected = HostStatus::Connected(daemon.client.clone());
        self.status.send_replace(connected);
    }

    fn turn_to(&mut self, worktree: &WorktreeId) {
        self.cx
            .update(|cx| change(cx, |store| store.select_worktree(Some(worktree))));
        self.cx.run_until_parked();
    }

    fn close_tab(&mut self, tab: &TerminalTab) {
        self.cx
            .update(|cx| change(cx, |store| store.close_tab(tab.id)));
        self.cx.run_until_parked();
    }

    fn has_keyboard(&mut self, pane: PaneId) -> bool {
        let is_focused = |workspace: &mut Workspace, window: &mut Window, cx: &mut Context<_>| {
            let panes = workspace.panes().read(cx);
            let open = panes.pane(pane);
            open.is_some_and(|open| open.focus_handle(cx).is_focused(window))
        };
        self.window.update(&mut self.cx, is_focused).unwrap()
    }

    fn pass(&mut self, time: Duration) {
        self.cx.executor().advance_clock(time);
        self.cx.run_until_parked();
    }

    /// The clock moves too, for a pane waiting to be laid out.
    fn waits_until(&mut self, mut holds: impl FnMut(&mut TestAppContext) -> bool) -> bool {
        let cx = &mut self.cx;
        poll_until(PATIENCE, || {
            cx.executor().advance_clock(Duration::from_millis(100));
            cx.run_until_parked();
            holds(cx)
        })
    }
}

#[test]
fn a_project_removed_ends_the_shells_an_earlier_run_left_in_tabs_not_opened_since() {
    let host = OnHost::new();
    let (store, tab) = host.store_with_a_tab();
    host.leave_a_shell_running_in(&tab);
    let mut run = host.run_app_over(store);
    run.connect(&host.daemon);
    run.cx.run_until_parked();

    run.cx
        .update(|cx| projects::remove_project(&host.repository, cx));

    assert!(host.is_left_with_no_shell(&mut run));
}

#[test]
fn an_action_run_again_ends_the_run_it_replaces_on_its_host() {
    let host = OnHost::new();
    let (mut store, _) = host.store_with_a_tab();
    let ran_in = store
        .open_action_tab(&WorktreeId::new(&host.repository), "Serve")
        .unwrap();
    host.leave_a_shell_running_in(&ran_in);
    let mut run = host.run_app_over(store);
    run.connect(&host.daemon);
    run.cx.run_until_parked();

    let replaced = ran_in.focused_session_id;
    run.cx
        .update(|cx| change(cx, |store| store.replace_action_session(replaced)));

    assert!(host.is_left_with_no_shell(&mut run));
}

#[test]
fn a_tab_closed_before_a_dead_link_is_noticed_ends_its_shell_once_the_host_is_back() {
    let mut host = OnHost::new();
    let (store, tab) = host.store_with_a_tab();
    let mut run = host.run_app_over(store);
    run.connect(&host.daemon);
    run.turn_to(&WorktreeId::new(&host.repository));
    assert!(run.waits_until(|_| host.has_started(tab.focused_session_id.uuid())));

    host.runtime.block_on(host.daemon.stall_link());
    run.close_tab(&tab);
    host.lose_link(&mut run);
    host.host_comes_back(&run);

    assert!(host.is_left_with_no_shell(&mut run));
}

#[test]
fn a_tab_closed_while_its_host_is_away_ends_its_shell_though_the_app_quit_first() {
    let mut host = OnHost::new();
    let (store, tab) = host.store_with_a_tab();
    host.leave_a_shell_running_in(&tab);
    let mut first_run = host.run_app_over(store);
    first_run.connect(&host.daemon);
    first_run.cx.run_until_parked();

    host.lose_link(&mut first_run);
    first_run.close_tab(&tab);
    first_run.cx.update(save_at_quit_for_test);
    drop(first_run);
    let (store, _) = WorkspaceStore::restored_from(host.state_file());
    let mut next_run = host.run_app_over(store);
    host.host_comes_back(&next_run);

    assert!(host.is_left_with_no_shell(&mut next_run));
}

#[test]
fn a_tab_closed_as_its_shell_is_being_started_leaves_none_running() {
    let host = OnHost::new();
    let (store, tab) = host.store_with_a_tab();
    let mut run = host.run_app_over(store);
    run.connect(&host.daemon);
    run.turn_to(&WorktreeId::new(&host.repository));
    run.pass(Duration::from_secs(5));

    run.close_tab(&tab);

    assert!(run.waits_until(|cx| cx.read(|cx| hosts_owed_closes(cx).is_empty())));
    assert!(host.is_left_with_no_shell(&mut run));
}

#[test]
fn a_removed_projects_host_is_kept_for_its_closes_until_it_answers_or_cannot_be_reached() {
    for is_reached in [true, false] {
        let host = OnHost::new();
        let (store, _) = host.store_with_a_tab();
        let mut run = host.run_app_over(store);
        run.cx
            .update(|cx| projects::remove_project(&host.repository, cx));
        run.pass(LET_GO_AFTER * 2);
        let is_kept = run.cx.read(|cx| Hosts::state_of(HOST, cx).is_some());
        if is_reached {
            run.connect(&host.daemon);
        } else {
            let refused = HostStatus::Unreachable("refused".to_owned());
            run.status.send_replace(refused);
        }

        assert!(is_kept);
        assert!(run.waits_until(|cx| cx.read(|cx| Hosts::state_of(HOST, cx).is_none())));
        let is_owed = run.cx.read(|cx| !hosts_owed_closes(cx).is_empty());
        assert_eq!(is_owed, !is_reached);
    }
}

#[test]
fn a_tab_closed_while_its_host_is_away_never_starts_there() {
    let host = OnHost::new();
    let (mut store, closed) = host.store_with_a_tab();
    let kept = store
        .open_tab(&WorktreeId::new(&host.repository), None, None)
        .unwrap();
    let mut run = host.run_app_over(store);
    run.turn_to(&WorktreeId::new(&host.repository));
    run.pass(Duration::from_secs(5));

    run.close_tab(&closed);
    run.connect(&host.daemon);
    run.cx.run_until_parked();

    let is_open = || host.has_started(kept.focused_session_id.uuid());
    assert!(poll_until(PATIENCE, is_open));
    assert!(!host.has_started(closed.focused_session_id.uuid()));
}

#[test]
fn a_host_that_reboots_keeps_its_tabs_and_starts_their_shells_again() {
    let mut host = OnHost::new();
    let (store, tab) = host.store_with_a_tab();
    let pane = tab.focused_session_id;
    let mut run = host.run_app_over(store);
    run.connect(&host.daemon);
    run.turn_to(&WorktreeId::new(&host.repository));
    assert!(run.waits_until(|_| host.has_started(pane.uuid())));
    assert!(run.has_keyboard(pane));

    host.reboot(&mut run);

    assert!(run.waits_until(|_| host.has_started(pane.uuid())));
    let kept = run.cx.read(|cx| saved_workspace(cx).unwrap().tabs.clone());
    assert_eq!(kept, [tab]);
    assert!(run.has_keyboard(pane));
}
