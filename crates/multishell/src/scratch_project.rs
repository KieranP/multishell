//! A scratch repository open as a project, with this machine's daemon behind
//! it, for tests of what the app does with git.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Duration;

use gpui::{Task, TestAppContext};
use multishell_core::store::{StateFile, WorkspaceStore};
use multishell_test_support::scratch::{physical_path, scratch_dir};

use crate::hosts::Hosts;
use crate::workspace_state::set_store_for_test;
use crate::worktrees::refresh_project;

pub(crate) struct Scratch {
    _folder: tempfile::TempDir,
    pub(crate) root: PathBuf,
    pub(crate) repository: PathBuf,
    pub(crate) cx: TestAppContext,
}

pub(crate) fn git(directory: &Path, arguments: &[&str]) {
    let output = run_git(directory, arguments);
    assert!(output.status.success(), "{output:?}");
}

pub(crate) fn git_output(directory: &Path, arguments: &[&str]) -> String {
    let output = run_git(directory, arguments);
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

/// `git` where it may exit non-zero, as one stopping on a conflict does.
pub(crate) fn try_git(directory: &Path, arguments: &[&str]) {
    let _stopped = run_git(directory, arguments);
}

fn run_git(directory: &Path, arguments: &[&str]) -> Output {
    Command::new("git")
        .current_dir(directory)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(arguments)
        .output()
        .unwrap()
}

pub(crate) fn scratch() -> Scratch {
    let folder = scratch_dir("shared-in-use");
    let root = physical_path(folder.path()).unwrap();
    let repository = root.join("repo");
    std::fs::create_dir(&repository).unwrap();
    git(&repository, &["init", "-q", "-b", "main"]);
    git(
        &repository,
        &["commit", "-q", "--allow-empty", "-m", "first"],
    );
    let (mut store, _) = WorkspaceStore::restored_from(StateFile::new(root.join("state.json")));
    store.add_project(&repository, None);
    store.set_trashes_removed_worktrees(false);
    store.set_opens_terminal_on_create(false);
    store.set_opens_terminal_on_select(false);
    let cx = TestAppContext::single();
    cx.executor().allow_parking();
    cx.update(|cx| {
        set_store_for_test(store, cx);
        Hosts::start_for_test(cx);
    });
    let mut scratch = Scratch {
        _folder: folder,
        root,
        repository: repository.clone(),
        cx,
    };
    let refreshed = scratch.cx.update(|cx| refresh_project(repository, cx));
    scratch.finish(refreshed);
    scratch
}

impl Scratch {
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

    pub(crate) fn until(&mut self, mut holds: impl FnMut(&mut TestAppContext) -> bool) {
        let cx = &mut self.cx;
        let held = multishell_test_support::wait::poll_until(Duration::from_secs(60), || {
            cx.run_until_parked();
            holds(cx)
        });
        assert!(held);
    }
}
