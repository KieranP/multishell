//! A scratch repository open as a project, with this machine's daemon behind
//! it, for tests of what the app does with git.

use multishell_core::model::project::ProjectId;
use multishell_core::model::worktree::{WorktreeId, WorktreeRowId};
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{App, Task, TestAppContext};
use multishell_core::store::{StateFile, WorkspaceStore};
use multishell_daemon::test_support::LinkedDaemon;
use multishell_test_support::scratch::{scratch_dir, shell_wait_for};

use crate::dialogs::alert_words::AlertWords;
use crate::hosts::Hosts;
use crate::workspace_state::set_store_for_test;
use crate::worktrees::refresh_project;

pub(crate) use multishell_git::test_repository::{git_in as git, try_git};

pub(crate) struct Scratch {
    _folder: tempfile::TempDir,
    pub(crate) root: PathBuf,
    pub(crate) repository: PathBuf,
    pub(crate) cx: TestAppContext,
}

/// A branch whose commit is gone, which `git for-each-ref` stops at.
pub(crate) fn make_branches_unlistable(repository: &Path) {
    let missing_commit = "12".repeat(20);
    std::fs::write(repository.join(".git/refs/heads/gone"), missing_commit).unwrap();
}

/// The host `scratch_on_a_host` has its project on.
pub(crate) const HOST: &str = "box";

pub(crate) fn scratch() -> Scratch {
    scratch_on(None, |_| {})
}

/// The project is on `HOST`, whose daemon runs here behind a link to cut.
pub(crate) fn scratch_on_a_host() -> (Scratch, LinkedDaemon) {
    let mut linked = None;
    let scratch = scratch_on(Some(HOST), |cx| {
        let runtime = Hosts::runtime(cx).unwrap();
        let daemon = runtime.block_on(LinkedDaemon::connect());
        Hosts::connect_for_test(HOST, daemon.client.clone(), cx);
        linked = Some(daemon);
    });
    (scratch, linked.unwrap())
}

/// What an alert says of `HOST` once its link is cut.
pub(crate) fn host_not_connected() -> AlertWords {
    AlertWords::new(
        "Cannot reach box".to_owned(),
        "Its connection is down. Try again once the host is back.".to_owned(),
    )
}

pub(crate) fn cut_link(daemon: &LinkedDaemon, cx: &App) {
    Hosts::runtime(cx).unwrap().block_on(daemon.cut_link());
}

/// `HOST` back after a drop, over a new connection.
pub(crate) fn connect_again(daemon: &LinkedDaemon, cx: &mut App) -> LinkedDaemon {
    let again = Hosts::runtime(cx).unwrap().block_on(daemon.connect_again());
    Hosts::connect_for_test(HOST, again.client.clone(), cx);
    again
}

pub(crate) fn stall_link(daemon: &LinkedDaemon, cx: &App) {
    Hosts::runtime(cx).unwrap().block_on(daemon.stall_link());
}

/// The title of an alert where the link to `HOST` is cut partway.
pub(crate) const DROPPED: &str = "The connection to box dropped";

/// Marks that it has begun, then waits to be let go of.
pub(crate) fn waiting_script(scratch: &Scratch) -> String {
    let (begun, let_go) = (scratch.root.join("begun"), scratch.root.join("let-go"));
    format!(": > '{}'\n{}", begun.display(), shell_wait_for(&let_go))
}

pub(crate) fn cut_once_begun(scratch: &mut Scratch, daemon: &LinkedDaemon) {
    let begun = scratch.root.join("begun");
    scratch.until(|_| begun.exists());
    scratch.cx.update(|cx| cut_link(daemon, cx));
}

pub(crate) fn let_go(scratch: &Scratch) {
    std::fs::write(scratch.root.join("let-go"), "").unwrap();
}

fn scratch_on(host: Option<&str>, connect: impl FnOnce(&mut App)) -> Scratch {
    let folder = scratch_dir("shared-in-use");
    let root = folder.path().to_path_buf();
    let repository = root.join("repo");
    std::fs::create_dir(&repository).unwrap();
    git(&repository, &["init", "-q", "-b", "main"]);
    git(
        &repository,
        &["commit", "-q", "--allow-empty", "-m", "first"],
    );
    let (mut store, _) = WorkspaceStore::restored_from(StateFile::new(root.join("state.json")));
    store.add_project(&repository, host);
    store.set_trashes_removed_worktrees(false);
    store.set_opens_terminal_on_create(false);
    store.set_opens_terminal_on_select(false);
    let cx = TestAppContext::single();
    cx.executor().allow_parking();
    cx.update(|cx| {
        set_store_for_test(store, cx);
        Hosts::start_for_test(cx);
        connect(cx);
    });
    let mut scratch = Scratch {
        _folder: folder,
        root,
        repository: repository.clone(),
        cx,
    };
    let refreshed = scratch
        .cx
        .update(|cx| refresh_project(ProjectId::new(&repository), cx));
    scratch.finish(refreshed);
    scratch
}

impl Scratch {
    /// The scratch repository's own row for the worktree at `folder`.
    pub(crate) fn row(&self, folder: &Path) -> WorktreeRowId {
        WorktreeRowId {
            project: ProjectId::new(&self.repository),
            worktree: WorktreeId::new(folder),
        }
    }

    #[track_caller]
    pub(crate) fn finish<T: 'static>(&mut self, task: Task<T>) -> T {
        let mut answer = None;
        let (sent, received) = std::sync::mpsc::channel();
        self.cx
            .update(|cx| {
                cx.spawn(async move |_| {
                    let _ended = sent.send(task.await);
                })
            })
            .detach();
        self.until(|_| {
            answer = received.try_recv().ok();
            answer.is_some()
        });
        answer.unwrap()
    }

    #[track_caller]
    pub(crate) fn until(&mut self, mut holds: impl FnMut(&mut TestAppContext) -> bool) {
        let cx = &mut self.cx;
        let held = multishell_test_support::wait::poll_until(Duration::from_secs(60), || {
            cx.run_until_parked();
            holds(cx)
        });
        assert!(held);
    }
}
