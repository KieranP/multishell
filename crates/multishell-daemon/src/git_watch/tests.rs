use std::time::Duration;

use tokio::sync::mpsc::UnboundedReceiver;

use super::*;
use crate::git::test_repository::{git_in, repository};
use crate::git::{MergeEvidence, StatusCounting};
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
        let deadline = tokio::time::Instant::now() + PATIENCE;
        loop {
            let event = tokio::time::timeout_at(deadline, self.events.recv())
                .await
                .expect("the awaited event came in time")
                .expect("the watch kept running");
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
        let deadline = tokio::time::Instant::now() + wait;
        while let Ok(Some(event)) = tokio::time::timeout_at(deadline, self.events.recv()).await {
            if matches(&event) {
                return true;
            }
        }
        false
    }
}

fn worktree(folder: &Path, branch: &str, is_primary: bool) -> WatchedWorktree {
    WatchedWorktree {
        folder: folder.to_path_buf(),
        branch: Some(branch.to_owned()),
        is_primary,
        is_bare: false,
        is_wanted: true,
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
    }
}

fn linked_worktree(top: &Path, branch: &str) -> PathBuf {
    let folder = top.with_file_name(branch.replace('/', "-"));
    git_in(
        top,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            branch,
            folder.to_str().unwrap(),
        ],
    );
    folder
}

#[tokio::test]
async fn a_watched_worktree_reports_its_status_branches_and_presence_at_once() {
    let (_scratch, top) = repository();
    std::fs::write(top.join("new.txt"), "a\nb\n").unwrap();

    let mut watch = watching(order_of(&top, vec![worktree(&top, "main", true)], true)).await;

    let (mut status, mut base) = (None, None);
    while status.is_none() || base.is_none() {
        watch
            .until(|event| {
                match event {
                    GitStateEvent::Status { status: read, .. } => status = Some(read),
                    GitStateEvent::Branches { default_branch, .. } => base = Some(default_branch),
                    _ => {}
                }
                Some(())
            })
            .await;
    }
    let status = status.unwrap();
    assert_eq!((status.untracked, status.insertions), (1, 2));
    assert_eq!(
        base.flatten().map(|it| it.short_name).as_deref(),
        Some("main")
    );
}

#[tokio::test]
async fn a_file_written_in_a_worktree_reads_its_status_again() {
    let (_scratch, top) = repository();
    let mut watch = watching(order_of(&top, vec![worktree(&top, "main", true)], true)).await;
    watch
        .status_where(&top, |status| status.is_clean_and_in_sync())
        .await;

    std::fs::write(top.join("new.txt"), "a\n").unwrap();

    watch
        .status_where(&top, |status| status.untracked == 1)
        .await;
}

#[tokio::test]
async fn a_change_only_under_an_ignored_folder_reads_no_status() {
    let (_scratch, top) = repository();
    std::fs::write(top.join(".gitignore"), "node_modules/\n").unwrap();
    git_in(&top, &["add", ".gitignore"]);
    git_in(&top, &["commit", "-q", "-m", "ignore"]);
    std::fs::create_dir_all(top.join("node_modules/pkg")).unwrap();
    let mut watch = watching(order_of(&top, vec![worktree(&top, "main", true)], true)).await;
    watch
        .status_where(&top, |status| status.is_clean_and_in_sync())
        .await;

    std::fs::write(top.join("node_modules/pkg/index.js"), "x\n").unwrap();
    let ignored_read = watch
        .sees_within(Duration::from_secs(2), |event| {
            matches!(event, GitStateEvent::Status { .. })
        })
        .await;
    std::fs::write(top.join("seen.txt"), "x\n").unwrap();

    assert!(!ignored_read);
    watch
        .status_where(&top, |status| status.untracked == 1)
        .await;
}

#[tokio::test]
async fn a_watch_behind_another_window_reads_no_status_until_it_comes_to_the_front() {
    let (_scratch, top) = repository();
    let worktrees = vec![worktree(&top, "main", true)];
    let mut watch = watching(order_of(&top, worktrees.clone(), false)).await;
    std::fs::write(top.join("new.txt"), "a\n").unwrap();

    let read_behind = watch
        .sees_within(Duration::from_secs(2), |event| {
            matches!(event, GitStateEvent::Status { .. })
        })
        .await;
    watch.client.watch_git(order_of(&top, worktrees, true));

    assert!(!read_behind);
    watch
        .status_where(&top, |status| status.untracked == 1)
        .await;
}

#[tokio::test]
async fn a_worktree_added_outside_the_app_asks_for_a_list() {
    let (_scratch, top) = repository();
    let mut watch = watching(order_of(&top, vec![worktree(&top, "main", true)], false)).await;
    watch
        .until(|event| matches!(event, GitStateEvent::ProjectPresence { .. }).then_some(()))
        .await;

    linked_worktree(&top, "feature");

    watch
        .until(|event| matches!(event, GitStateEvent::WorktreesChanged { .. }).then_some(()))
        .await;
}

#[tokio::test]
async fn a_checkout_in_a_watched_worktree_asks_for_a_list() {
    let (_scratch, top) = repository();
    let mut watch = watching(order_of(&top, vec![worktree(&top, "main", true)], true)).await;
    watch.status_where(&top, |_| true).await;

    git_in(&top, &["checkout", "-q", "-b", "elsewhere"]);

    watch
        .until(|event| matches!(event, GitStateEvent::WorktreesChanged { .. }).then_some(()))
        .await;
}

#[tokio::test]
async fn a_project_folder_moved_away_and_back_reports_its_presence_each_time() {
    let (scratch, top) = repository();
    let mut watch = watching(order_of(&top, vec![worktree(&top, "main", true)], false)).await;
    let presence = |wanted: bool| {
        move |event| match event {
            GitStateEvent::ProjectPresence { is_missing, .. } if is_missing == wanted => Some(()),
            _ => None,
        }
    };
    watch.until(presence(false)).await;
    let away = scratch.path().join("away");

    std::fs::rename(&top, &away).unwrap();
    watch.until(presence(true)).await;
    std::fs::rename(&away, &top).unwrap();

    watch.until(presence(false)).await;
}

#[tokio::test]
async fn a_branch_merged_into_the_trunk_is_reported_merged() {
    let (_scratch, top) = repository();
    let tree = linked_worktree(&top, "work");
    git_in(&tree, &["commit", "-q", "--allow-empty", "-m", "work"]);
    git_in(
        &top,
        &["merge", "-q", "--no-ff", "-m", "merge work", "work"],
    );
    let worktrees = vec![worktree(&top, "main", true), worktree(&tree, "work", false)];

    let mut watch = watching(order_of(&top, worktrees, true)).await;

    let states = watch
        .until(|event| match event {
            GitStateEvent::Merges { states, .. } => Some(states),
            _ => None,
        })
        .await;
    let merged = MergeState::Merged {
        evidence: MergeEvidence::Ancestor,
        into: "main".to_owned(),
    };
    assert_eq!(states, HashMap::from([("work".to_owned(), merged)]));
}

#[tokio::test]
async fn a_forced_read_answers_even_behind_another_window() {
    let (_scratch, top) = repository();
    std::fs::write(top.join("new.txt"), "a\n").unwrap();
    let watch = watching(order_of(&top, vec![worktree(&top, "main", true)], false)).await;

    let status = watch.client.read_status(top.clone()).await.unwrap();

    assert_eq!(status.map(|it| it.untracked), Some(1));
    assert_eq!(
        watch
            .client
            .read_status(top.join("elsewhere"))
            .await
            .unwrap(),
        None
    );
}

#[test]
fn changes_gather_for_the_next_read_until_a_whole_read_covers_them() {
    let mut pending = Pending::Paths(vec![PathBuf::from("a")]);
    pending.add(Pending::Paths(vec![PathBuf::from("b")]));
    assert_eq!(
        pending,
        Pending::Paths(vec![PathBuf::from("a"), PathBuf::from("b")])
    );
    pending.add(Pending::Everything);
    assert_eq!(pending, Pending::Everything);
    pending.add(Pending::Paths(vec![PathBuf::from("c")]));
    assert_eq!(pending, Pending::Everything);
}

#[tokio::test]
async fn a_project_created_after_its_first_watch_reports_new_worktrees() {
    let scratch = multishell_test_support::scratch::scratch_dir("git");
    let top = multishell_test_support::scratch::physical_path(scratch.path())
        .unwrap()
        .join("later");
    let mut watch = watching(order_of(&top, vec![worktree(&top, "main", true)], false)).await;
    watch
        .until(|event| match event {
            GitStateEvent::ProjectPresence {
                is_missing: true, ..
            } => Some(()),
            _ => None,
        })
        .await;
    std::fs::create_dir(&top).unwrap();
    git_in(&top, &["init", "-q", "-b", "main"]);
    git_in(&top, &["commit", "-q", "--allow-empty", "-m", "first"]);
    watch
        .until(|event| match event {
            GitStateEvent::ProjectPresence {
                is_missing: false, ..
            } => Some(()),
            _ => None,
        })
        .await;
    watch
        .until(|event| match event {
            GitStateEvent::WorktreesChanged { .. } => Some(()),
            _ => None,
        })
        .await;

    linked_worktree(&top, "feature");

    assert!(
        watch
            .sees_within(Duration::from_secs(8), |event| {
                matches!(event, GitStateEvent::WorktreesChanged { .. })
            })
            .await
    );
}

#[tokio::test]
async fn with_no_git_on_the_path_a_due_scan_does_not_wake_the_watch_again_at_once() {
    let (_scratch, top) = repository();
    let (frames, _received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames);
    watch.git = None;
    watch
        .apply_order(order_of(&top, vec![worktree(&top, "main", true)], true))
        .await;
    tokio::time::sleep(Duration::from_millis(10)).await;
    watch.start_due_work();
    let wake = watch.next_wake();
    assert!(
        wake.is_none_or(|it| it > Instant::now()),
        "wakes again at once: {wake:?} vs {:?}",
        Instant::now()
    );
}

async fn finished_within(watch: &mut GitWatch, wait: Duration) -> Option<Finished> {
    let reads = watch.finished_reads.as_mut().unwrap();
    tokio::time::timeout(wait, reads.recv())
        .await
        .ok()
        .flatten()
}

#[tokio::test]
async fn a_status_read_waits_for_one_of_the_watchs_eight_slots() {
    let (_scratch, top) = repository();
    let (frames, _received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames);
    watch
        .apply_order(order_of(&top, vec![worktree(&top, "main", true)], false))
        .await;
    let held = watch
        .status_read_slots
        .clone()
        .acquire_many_owned(8)
        .await
        .unwrap();
    let (reply, _answer) = oneshot::channel();

    watch.force_read(&top, reply);
    let while_held = finished_within(&mut watch, Duration::from_millis(500)).await;
    drop(held);
    let once_free = finished_within(&mut watch, Duration::from_secs(10)).await;

    assert!(while_held.is_none());
    assert!(matches!(once_free, Some(Finished::Status { .. })));
}

#[tokio::test]
async fn a_branch_scan_waits_for_one_of_the_watchs_four_slots() {
    let (_scratch, top) = repository();
    let (frames, _received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames);
    watch
        .apply_order(order_of(&top, vec![worktree(&top, "main", true)], false))
        .await;
    let held = watch
        .scan_slots
        .clone()
        .acquire_many_owned(4)
        .await
        .unwrap();

    watch.start_scan(&top);
    let while_held = finished_within(&mut watch, Duration::from_millis(500)).await;
    drop(held);
    let once_free = finished_within(&mut watch, Duration::from_secs(10)).await;

    assert!(while_held.is_none());
    assert!(matches!(once_free, Some(Finished::Scan { .. })));
}
