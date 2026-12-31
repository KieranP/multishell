mod branch_scans;
mod changed_files;
mod finding_git;
mod merge_verdicts;
mod project_looks;
mod shared_settings;
mod stalled_mounts;
mod status_reads;
mod unfinished_updates;
mod worktree_lists;

use std::time::Duration;

use multishell_git::test_repository::{git_in, linked_worktree, repository};
use multishell_git::{LocalBranch, StatusCounting, git_on_path};
use tokio::sync::mpsc::UnboundedReceiver;

use super::*;
use crate::{Client, DaemonSetup, connect_in_process};

/// Long enough for FSEvents' latency, the settle and git on a busy machine.
const PATIENCE: Duration = Duration::from_secs(15);

struct Watching {
    client: Client,
    events: UnboundedReceiver<GitStateEvent>,
}

async fn watching(order: GitWatchOrder) -> Watching {
    let client = connect_in_process(DaemonSetup::default()).await.unwrap();
    let events = client.git_state_events();
    client.watch_git(order);
    Watching { client, events }
}

impl Watching {
    /// The first event `matches` accepts, skipping the rest.
    async fn until<T>(&mut self, mut matches: impl FnMut(GitStateEvent) -> Option<T>) -> T {
        let deadline = Instant::now() + PATIENCE;
        let mut skipped = Vec::new();
        loop {
            let Ok(event) = tokio::time::timeout_at(deadline, self.events.recv()).await else {
                panic!("the awaited event did not come in time, but these did: {skipped:#?}");
            };
            let event = event.expect("the watch kept running");
            skipped.push(format!("{event:?}"));
            if let Some(found) = matches(event) {
                return found;
            }
        }
    }

    async fn status_where(
        &mut self,
        folder: &Path,
        holds: impl Fn(&WorktreeStatus) -> bool,
    ) -> WorktreeStatus {
        self.until(|event| match event {
            GitStateEvent::Status { worktree, status } if worktree == folder && holds(&status) => {
                Some(status)
            }
            _ => None,
        })
        .await
    }

    /// Whether any event `matches` comes within `wait`.
    async fn sees_within(
        &mut self,
        wait: Duration,
        matches: impl Fn(&GitStateEvent) -> bool,
    ) -> bool {
        let deadline = Instant::now() + wait;
        while let Ok(Some(event)) = tokio::time::timeout_at(deadline, self.events.recv()).await {
            if matches(&event) {
                return true;
            }
        }
        false
    }
}

/// A watch the test steps itself, and what it would send the app.
fn watch_with_no_order() -> (GitWatch, mpsc::Receiver<Frame>) {
    let (frames, received) = mpsc::channel(16);
    let watch = GitWatch::new(frames, git_on_path(), Arc::default());
    (watch, received)
}

/// `watch_with_no_order` once it has taken in an order for `top`'s own checkout alone.
async fn watch_of_one_checkout(
    top: &Path,
    is_frontmost: bool,
) -> (GitWatch, mpsc::Receiver<Frame>) {
    let (mut watch, received) = watch_with_no_order();
    let order = order_of(top, vec![worktree(top, "main", true)], is_frontmost);
    apply(&mut watch, order).await;
    (watch, received)
}

/// A worktree on `work`, a branch with a commit that main has merged.
fn merged_worktree(top: &Path) -> PathBuf {
    let tree = linked_worktree(top, "work");
    git_in(&tree, &["commit", "-q", "--allow-empty", "-m", "work"]);
    git_in(top, &["merge", "-q", "--no-ff", "-m", "merge work", "work"]);
    tree
}

fn worktree(folder: &Path, branch: &str, is_primary: bool) -> WatchedWorktree {
    WatchedWorktree {
        folder: folder.to_path_buf(),
        branch: Some(branch.to_owned()),
        is_primary,
        is_bare: false,
        is_wanted: true,
        ..WatchedWorktree::default()
    }
}

fn order_of(project: &Path, worktrees: Vec<WatchedWorktree>, is_frontmost: bool) -> GitWatchOrder {
    GitWatchOrder {
        projects: vec![WatchedProject {
            folder: project.to_path_buf(),
            default_branch_override: None,
            worktrees,
        }],
        counting: StatusCounting::default(),
        is_frontmost,
        ..GitWatchOrder::default()
    }
}

/// The order, with every look and read it began taken in.
async fn apply(watch: &mut GitWatch, order: GitWatchOrder) {
    watch.apply_order(order);
    settle(watch).await;
}

async fn settle(watch: &mut GitWatch) {
    while is_busy(watch) {
        let done = finished_within(watch, PATIENCE).await;
        watch.finish(done.expect("what was begun finished in time"));
    }
}

fn is_busy(watch: &GitWatch) -> bool {
    let is_reading =
        |(folder, row): (&PathBuf, &Row)| !row.is_watched || watch.status_log.is_reading(folder);
    watch.rows.iter().any(is_reading)
        || watch
            .projects
            .values()
            .any(|it| it.holds_reads() || it.is_scanning || it.is_reading_merges)
}

/// The reflog reads that follow a scan are taken in, not told of.
async fn finished_within(watch: &mut GitWatch, wait: Duration) -> Option<Finished> {
    let awaited = async {
        loop {
            let reads = watch.finished_work.as_mut().unwrap();
            match reads.recv().await? {
                own_branches @ Finished::OwnBranches { .. } => watch.finish(own_branches),
                finished => return Some(finished),
            }
        }
    };
    tokio::time::timeout(wait, awaited).await.ok().flatten()
}

fn scan_with_branches(costly: &[&str]) -> (BranchScan, PublishedBranches) {
    let scan = BranchScan {
        default_branch: Some(multishell_git::DefaultBranch {
            short_name: "main".to_owned(),
            name_without_remote: "main".to_owned(),
            tip: "base-tip".to_owned(),
            full_name: "refs/heads/main".to_owned(),
        }),
        branches: costly
            .iter()
            .map(|name| {
                let branch = LocalBranch {
                    tip: format!("{name}-tip"),
                    last_commit: None,
                    is_upstream_gone: false,
                };
                ((*name).to_owned(), branch)
            })
            .collect(),
        ..BranchScan::default()
    };
    (scan, PublishedBranches::default())
}

fn relists(watch: &mut GitWatch) -> usize {
    std::mem::take(&mut watch.outbox)
        .into_iter()
        .filter(|event| matches!(event, GitStateEvent::WorktreesChanged { .. }))
        .count()
}
