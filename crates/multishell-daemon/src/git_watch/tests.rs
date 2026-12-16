use std::time::Duration;

use multishell_test_support::rerun::is_rerun_holding;
use multishell_test_support::scratch::scratch_dir;
use tokio::sync::mpsc::UnboundedReceiver;

use super::*;
use crate::git::test_repository::{git_in, repository, try_git};
use crate::git::{
    MergeEvidence, StatusCounting, UpdateMethod, git_on_path, record_directory_from_git_file,
};
use crate::services::environment_finding_no_tool;
use crate::worktrees::{UpdateAbort, UpdateAbortOutcome};
use crate::{Client, DaemonSetup, connect_in_process};

/// Long enough for FSEvents' latency, the settle and git on a busy machine.
const PATIENCE: Duration = Duration::from_secs(15);
const LATE_GIT: &str = "MULTISHELL_TEST_LATE_GIT";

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
        ..WatchedWorktree::default()
    }
}

fn order_of(project: &Path, worktrees: Vec<WatchedWorktree>, is_frontmost: bool) -> GitWatchOrder {
    GitWatchOrder {
        projects: vec![WatchedProject {
            folder: project.to_path_buf(),
            default_branch_override: None,
            integrations: Vec::new(),
            worktrees,
        }],
        counting: StatusCounting::default(),
        is_frontmost,
        panel: None,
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

fn worktree_clashing_with_main(top: &Path) -> PathBuf {
    let tree = linked_worktree(top, "work");
    for (folder, text) in [(top, "from main\n"), (&tree, "from work\n")] {
        std::fs::write(folder.join("clash.txt"), text).unwrap();
        git_in(folder, &["add", "clash.txt"]);
        git_in(folder, &["commit", "-q", "-m", "clash"]);
    }
    tree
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
async fn a_scan_tells_the_tip_of_each_worktrees_branch_and_of_no_other() {
    let (_scratch, top) = repository();
    git_in(&top, &["branch", "checked-out-nowhere"]);
    let mut watch = watching(order_of(&top, vec![worktree(&top, "main", true)], true)).await;

    let tips = watch
        .until(|event| match event {
            GitStateEvent::Branches { tips, .. } => Some(tips),
            _ => None,
        })
        .await;

    let head = git_in(&top, &["rev-parse", "HEAD"]);
    assert_eq!(tips, HashMap::from([("main".to_owned(), head)]));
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
async fn a_folder_reported_changed_is_counted_for_the_debug_tools() {
    let (_scratch, top) = repository();
    let mut watch = watching(order_of(&top, vec![worktree(&top, "main", true)], true)).await;
    watch
        .status_where(&top, |status| status.is_clean_and_in_sync())
        .await;
    let before = watch.client.read_debug_counts().await.unwrap().file_events;

    std::fs::write(top.join("new.txt"), "a\n").unwrap();
    watch
        .status_where(&top, |status| status.untracked == 1)
        .await;

    let after = watch.client.read_debug_counts().await.unwrap().file_events;
    assert!(after > before, "{before} then {after}");
}

#[tokio::test]
async fn an_edit_leaving_the_counts_alone_still_names_the_file_it_touched() {
    let (_scratch, top) = repository();
    std::fs::write(top.join("a.txt"), "x\n").unwrap();
    git_in(&top, &["add", "a.txt"]);
    git_in(&top, &["commit", "-q", "-m", "a"]);
    std::fs::write(top.join("a.txt"), "y\n").unwrap();
    let mut watch = watching(order_of(&top, vec![worktree(&top, "main", true)], true)).await;
    watch
        .status_where(&top, |status| status.unstaged == 1)
        .await;

    std::fs::write(top.join("a.txt"), "z\n").unwrap();

    watch
        .until(|event| match event {
            GitStateEvent::FilesChanged { worktree, paths }
                if worktree == top
                    && paths.as_ref().is_none_or(|paths| {
                        paths.iter().any(|path| path.is_empty() || path == "a.txt")
                    }) =>
            {
                Some(())
            }
            _ => None,
        })
        .await;
}

#[tokio::test]
async fn a_commit_in_an_embedded_repository_names_its_folder_as_changed() {
    let (_scratch, top) = repository();
    let embedded = top.join("libs/embedded");
    std::fs::create_dir_all(&embedded).unwrap();
    git_in(&embedded, &["init", "-q"]);
    std::fs::write(embedded.join("a.txt"), "x\n").unwrap();
    git_in(&embedded, &["add", "a.txt"]);
    let mut watch = watching(order_of(&top, vec![worktree(&top, "main", true)], true)).await;
    watch.status_where(&top, |_| true).await;

    git_in(&embedded, &["commit", "-q", "-m", "a"]);

    watch
        .until(|event| match event {
            GitStateEvent::FilesChanged {
                paths: Some(paths), ..
            } => paths
                .iter()
                .any(|path| path == "libs/embedded")
                .then_some(()),
            _ => None,
        })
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
    let clean = watch
        .status_where(&top, |status| status.is_clean_and_in_sync())
        .await;

    std::fs::write(top.join("node_modules/pkg/index.js"), "x\n").unwrap();
    let ignored_read = watch
        .sees_within(Duration::from_secs(2), |event| {
            matches!(event, GitStateEvent::Status { status, .. }
                if status.marks.listing != clean.marks.listing)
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
async fn behind_another_app_the_worktree_whose_files_the_window_shows_is_read_and_no_other() {
    let (_scratch, top) = repository();
    let tree = linked_worktree(&top, "work");
    let worktrees = vec![worktree(&top, "main", true), worktree(&tree, "work", false)];
    let panel = |is_read_behind| {
        Some(WatchedPanel {
            worktree: tree.clone(),
            page: None,
            opened_runs: Vec::new(),
            is_read_behind,
        })
    };
    let behind = |is_read_behind| GitWatchOrder {
        panel: panel(is_read_behind),
        ..order_of(&top, worktrees.clone(), false)
    };
    let mut watch = watching(behind(false)).await;
    let is_any_status = |event: &GitStateEvent| matches!(event, GitStateEvent::Status { .. });
    let wait = Duration::from_secs(2);
    assert!(!watch.sees_within(wait, is_any_status).await);

    watch.client.watch_git(behind(true));
    watch
        .status_where(&tree, WorktreeStatus::is_clean_and_in_sync)
        .await;
    std::fs::write(top.join("new.txt"), "a\n").unwrap();
    assert!(!watch.sees_within(wait, is_any_status).await);
    std::fs::write(tree.join("new.txt"), "a\n").unwrap();

    watch
        .status_where(&tree, |status| status.untracked == 1)
        .await;
}

#[tokio::test]
async fn a_new_file_renamed_is_reported_though_every_count_stands() {
    let (_scratch, top) = repository();
    std::fs::write(top.join("notes.txt"), "a\n").unwrap();
    let mut watch = watching(order_of(&top, vec![worktree(&top, "main", true)], true)).await;
    let named_notes = watch
        .status_where(&top, |status| status.untracked == 1)
        .await;

    std::fs::rename(top.join("notes.txt"), top.join("ideas.txt")).unwrap();

    let renamed = watch
        .status_where(&top, |it| it.marks.listing != named_notes.marks.listing)
        .await;
    assert_eq!(renamed.untracked, 1);
}

#[tokio::test]
async fn a_default_branch_chosen_behind_another_app_is_looked_for_at_once() {
    let (_scratch, top) = repository();
    git_in(&top, &["branch", "develop"]);
    let mut order = order_of(&top, vec![worktree(&top, "main", true)], false);
    let mut watch = watching(order.clone()).await;
    watch
        .until(|event| matches!(event, GitStateEvent::ProjectPresence { .. }).then_some(()))
        .await;

    order.projects[0].default_branch_override = Some("develop".to_owned());
    watch.client.watch_git(order);

    watch
        .until(|event| match event {
            GitStateEvent::Branches {
                default_branch: Some(found),
                ..
            } => (found.short_name == "develop").then_some(()),
            _ => None,
        })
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

fn is_file_of(reading: &SharedSettingsReading, written: &str) -> bool {
    matches!(reading, SharedSettingsReading::File { text, .. } if text == written)
}

/// The next reading of the project's `.multishell.json` that `holds` accepts.
async fn shared_settings_where(
    watch: &mut Watching,
    holds: impl Fn(&SharedSettingsReading) -> bool,
) -> SharedSettingsReading {
    watch
        .until(|event| match event {
            GitStateEvent::SharedSettings { reading, .. } if holds(&reading) => Some(reading),
            _ => None,
        })
        .await
}

#[tokio::test]
async fn a_projects_shared_settings_are_read_at_first_watch_and_as_they_change_behind_other_apps() {
    let (_scratch, top) = repository();
    let file = top.join(".multishell.json");
    let mut watch = watching(order_of(&top, vec![worktree(&top, "main", true)], false)).await;
    let first = shared_settings_where(&mut watch, |_| true).await;
    assert_eq!(first, SharedSettingsReading::NoFile);

    for written in [
        r#"{ "postCreateHook": "npm ci" }"#,
        r#"{ "postCreateHook": "make" }"#,
    ] {
        std::fs::write(&file, written).unwrap();
        shared_settings_where(&mut watch, |it| is_file_of(it, written)).await;
    }
    std::fs::remove_file(&file).unwrap();

    shared_settings_where(&mut watch, |it| *it == SharedSettingsReading::NoFile).await;
}

#[tokio::test]
async fn a_project_that_goes_missing_keeps_its_shared_settings_as_last_read() {
    let (scratch, top) = repository();
    std::fs::write(top.join(".multishell.json"), "{}").unwrap();
    let mut watch = watching(order_of(&top, vec![worktree(&top, "main", true)], false)).await;
    shared_settings_where(&mut watch, |_| true).await;

    std::fs::rename(&top, scratch.path().join("away")).unwrap();
    watch
        .until(|event| {
            matches!(
                event,
                GitStateEvent::ProjectPresence {
                    is_missing: true,
                    ..
                }
            )
            .then_some(())
        })
        .await;

    let reads_again = watch
        .sees_within(Duration::from_secs(6), |event| {
            matches!(event, GitStateEvent::SharedSettings { .. })
        })
        .await;
    assert!(!reads_again);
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

    let verdicts = watch
        .until(|event| match event {
            GitStateEvent::Merges { verdicts, .. } => Some(verdicts),
            _ => None,
        })
        .await;
    let merged = MergeVerdict {
        state: merged_into_main(),
        branch_tip: git_in(&tree, &["rev-parse", "HEAD"]),
    };
    assert_eq!(verdicts, HashMap::from([("work".to_owned(), merged)]));
}

fn merged_into_main() -> MergeState {
    MergeState::Merged {
        evidence: MergeEvidence::Ancestor,
        into: "main".to_owned(),
    }
}

#[tokio::test]
async fn a_branch_whose_ref_is_gone_loses_its_verdict_and_is_asked_about_no_more() {
    let (_scratch, top) = repository();
    let (frames, _received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames, git_on_path(), None, Arc::default());
    let worktrees = vec![
        worktree(&top, "main", true),
        worktree(&top.join("a"), "a", false),
    ];
    watch.apply_order(order_of(&top, worktrees, true)).await;
    let (scan, published) = scan_with_branches(&["a"]);
    let basis = merge_bases(&watch.projects[&top].order, &scan)["a"].clone();
    watch.finish_scan(&top, Some((scan, published)));
    let landed = HashMap::from([("a".to_owned(), (merged_into_main(), basis))]);
    watch.finish_merges(&top, landed, HashMap::new());
    watch.outbox.clear();

    watch.finish_scan(&top, Some(scan_with_branches(&[])));

    let verdicts = watch.outbox.iter().find_map(|event| match event {
        GitStateEvent::Merges { verdicts, .. } => Some(verdicts),
        _ => None,
    });
    assert_eq!(verdicts, Some(&HashMap::new()));
    assert!(!watch.projects[&top].is_reading_merges);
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

#[tokio::test]
async fn a_merge_stopped_and_aborted_by_hand_is_reported_each_time() {
    let (_scratch, top) = repository();
    let tree = worktree_clashing_with_main(&top);
    let worktrees = vec![worktree(&top, "main", true), worktree(&tree, "work", false)];
    let mut watch = watching(order_of(&top, worktrees, true)).await;
    watch
        .status_where(&tree, |status| status.unfinished_update.is_none())
        .await;

    try_git(&tree, &["merge", "main"]);
    let stopped = watch
        .status_where(&tree, |status| status.unfinished_update.is_some())
        .await;
    try_git(&tree, &["merge", "--abort"]);
    watch
        .status_where(&tree, |status| status.unfinished_update.is_none())
        .await;

    assert_eq!(stopped.unfinished_update, Some(UpdateMethod::Merge));
    assert_eq!(stopped.conflicted, 1);
}

#[tokio::test]
async fn a_stop_is_read_and_aborted_over_the_connection() {
    let (_scratch, top) = repository();
    let tree = worktree_clashing_with_main(&top);
    try_git(&tree, &["rebase", "main"]);
    let client = connect_in_process(DaemonSetup::default()).await.unwrap();

    let conflicts = client.read_update_conflicts(tree.clone()).await.unwrap();
    assert_eq!(conflicts.unwrap().paths, ["clash.txt"]);
    let stop = client.read_unfinished_update(tree.clone()).await.unwrap();
    let stop = stop.unwrap();
    let abort = UpdateAbort {
        worktree: tree.clone(),
        method: stop.method,
        mark: stop.mark,
    };

    assert_eq!(
        client.abort_update(abort).await.unwrap(),
        UpdateAbortOutcome::Aborted
    );
    assert_eq!(client.read_unfinished_update(tree).await.unwrap(), None);
}

#[tokio::test]
async fn a_stop_is_read_though_its_conflicts_cannot_be_listed() {
    let (_scratch, top) = repository();
    let tree = worktree_clashing_with_main(&top);
    try_git(&tree, &["merge", "main"]);
    let record = record_directory_from_git_file(&tree).unwrap();
    std::fs::write(record.join("index"), "not an index").unwrap();
    let client = connect_in_process(DaemonSetup::default()).await.unwrap();

    let stop = client.read_unfinished_update(tree.clone()).await.unwrap();

    assert_eq!(stop.map(|it| it.method), Some(UpdateMethod::Merge));
    assert!(client.read_update_conflicts(tree).await.is_err());
}

#[tokio::test]
async fn a_forced_branch_read_answers_after_the_merges_it_moved_are_sent() {
    let (_scratch, top) = repository();
    let tree = linked_worktree(&top, "work");
    git_in(&tree, &["commit", "-q", "--allow-empty", "-m", "work"]);
    git_in(
        &top,
        &["merge", "-q", "--no-ff", "-m", "merge work", "work"],
    );
    let worktrees = vec![worktree(&top, "main", true), worktree(&tree, "work", false)];
    let mut watch = watching(order_of(&top, worktrees, false)).await;

    watch.client.read_branches(top.clone()).await.unwrap();

    let mut heard_merges = false;
    while let Ok(event) = watch.events.try_recv() {
        heard_merges |= matches!(event, GitStateEvent::Merges { .. });
    }
    assert!(heard_merges);
}

#[tokio::test]
async fn a_branch_read_of_a_project_not_watched_is_answered() {
    let (_scratch, top) = repository();
    let watch = watching(order_of(&top, Vec::new(), false)).await;

    let reading = watch.client.read_branches(top.join("elsewhere"));

    let answered = tokio::time::timeout(PATIENCE, reading).await;
    assert!(matches!(answered, Ok(Ok(()))));
}

#[tokio::test]
async fn a_branch_read_asked_amid_a_scan_waits_for_one_begun_after_it() {
    let (_scratch, top) = repository();
    let (frames, _received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames, git_on_path(), None, Arc::default());
    watch
        .apply_order(order_of(&top, vec![worktree(&top, "main", true)], false))
        .await;
    watch.start_scan(&top);
    let (reply, _answer) = oneshot::channel();
    watch.force_scan(&top, reply);

    let first = finished_within(&mut watch, PATIENCE).await.unwrap();
    watch.finish(first).await;
    let answered_by_the_first = watch.askers_to_answer.len();
    let second = finished_within(&mut watch, PATIENCE).await.unwrap();
    watch.finish(second).await;

    assert_eq!(answered_by_the_first, 0);
    assert_eq!(watch.askers_to_answer.len(), 1);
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
    let mut watch = GitWatch::new(frames, git_on_path(), None, Arc::default());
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

#[tokio::test]
async fn git_installed_after_the_watch_began_is_found_as_the_login_shell_is_asked_again() {
    let test = "git_watch::tests::git_installed_after_the_watch_began_is_found_as_the_login_shell_is_asked_again";
    let bin = scratch_dir("late-git");
    let git = git_on_path().unwrap_or_default();
    let held = [
        ("PATH", bin.path().to_str().unwrap()),
        (LATE_GIT, git.to_str().unwrap()),
    ];
    if !is_rerun_holding(&held, test) {
        return;
    }
    let git = std::env::var_os(LATE_GIT).unwrap();
    let link = PathBuf::from(std::env::var_os("PATH").unwrap()).join("git");
    std::os::unix::fs::symlink(&git, &link).unwrap();
    let (_scratch, top) = repository();
    std::fs::remove_file(&link).unwrap();
    let mut watch = watching(order_of(&top, vec![worktree(&top, "main", true)], true)).await;
    watch
        .until(|event| matches!(event, GitStateEvent::ProjectPresence { .. }).then_some(()))
        .await;

    std::os::unix::fs::symlink(&git, &link).unwrap();
    watch.client.ask_login_shell_again().await.unwrap();

    let listed_again = watch
        .until(|event| match event {
            GitStateEvent::WorktreesChanged { project } => Some(project),
            _ => None,
        })
        .await;
    assert_eq!(listed_again, top);
    watch.status_where(&top, |_| true).await;
}

#[tokio::test]
async fn the_services_start_once_git_is_found_and_a_git_gone_since_stays_in_use() {
    let (frames, _received) = mpsc::channel(16);
    let setup = ServiceWatchSetup {
        environment: Some(Arc::new(environment_finding_no_tool())),
        ..ServiceWatchSetup::default()
    };
    let mut watch = GitWatch::new(frames, None, Some(setup), Arc::default());
    assert!(watch.services.is_none());

    watch.adopt_git(git_on_path());
    watch.adopt_git(None);

    assert!(watch.services.is_some());
    assert_eq!(watch.git, git_on_path());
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
    let mut watch = GitWatch::new(frames, git_on_path(), None, Arc::default());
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
    let mut watch = GitWatch::new(frames, git_on_path(), None, Arc::default());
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

#[tokio::test]
async fn a_return_to_the_front_forgets_what_git_said_it_ignores() {
    let (_scratch, top) = repository();
    let (frames, _received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames, git_on_path(), None, Arc::default());
    watch
        .apply_order(order_of(&top, vec![worktree(&top, "main", true)], false))
        .await;
    let verdicts = watch.rows[&top].ignore.clone();
    let ignored = PathBuf::from("node_modules");
    verdicts.with(|it| {
        it.record(
            std::slice::from_ref(&ignored),
            &HashSet::from([ignored.clone()]),
        )
    });

    watch
        .apply_order(order_of(&top, vec![worktree(&top, "main", true)], true))
        .await;

    assert_eq!(verdicts.with(|it| it.is_ignored(&ignored)), None);
}

fn scan_with_branches(costly: &[&str]) -> (BranchScan, PublishedBranches) {
    let scan = BranchScan {
        default_branch: Some(crate::git::DefaultBranch {
            short_name: "main".to_owned(),
            name_without_remote: "main".to_owned(),
            tip: "base-tip".to_owned(),
            full_name: "refs/heads/main".to_owned(),
        }),
        tips: costly
            .iter()
            .map(|branch| ((*branch).to_owned(), format!("{branch}-tip")))
            .collect(),
        ..BranchScan::default()
    };
    (scan, PublishedBranches::default())
}

/// Two projects whose branches were each read before at a known cost, the
/// round their first order began already over.
async fn two_projects_read_before(
    first: &Path,
    second: &Path,
    budget: Duration,
) -> (GitWatch, mpsc::Receiver<Frame>) {
    let (frames, received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames, git_on_path(), None, Arc::default());
    let mut order = order_of(
        first,
        vec![
            worktree(first, "main", true),
            worktree(&first.join("a"), "a", false),
        ],
        true,
    );
    order.projects.push(WatchedProject {
        folder: second.to_path_buf(),
        default_branch_override: None,
        integrations: Vec::new(),
        worktrees: vec![
            worktree(second, "main", true),
            worktree(&second.join("b"), "b", false),
            worktree(&second.join("c"), "c", false),
        ],
    });
    watch.apply_order(order).await;
    for project in watch.projects.values_mut() {
        project.merges_share_round = false;
    }
    watch.merge_log = MergeReadLog::new(budget);
    let at = std::time::Instant::now();
    let costs = [(first, "a", 1500), (second, "b", 400), (second, "c", 400)];
    for (project, branch, millis) in costs {
        let key = MergeReadKey::new(project, branch);
        watch
            .merge_log
            .remember(key, Duration::from_millis(millis), at);
    }
    (watch, received)
}

#[tokio::test]
async fn the_projects_of_a_round_draw_their_merge_reads_from_one_budget() {
    let (_first_scratch, first) = repository();
    let (_second_scratch, second) = repository();
    let (mut watch, _received) =
        two_projects_read_before(&first, &second, Duration::from_secs(2)).await;

    watch.scan_every_project();
    watch.finish_scan(&first, Some(scan_with_branches(&["a"])));
    watch.finish_scan(&second, Some(scan_with_branches(&["b", "c"])));

    assert!(watch.merge_log.has_reads_left_over());
}

#[tokio::test]
async fn a_scan_outside_the_round_draws_on_a_budget_of_its_own() {
    let (_first_scratch, first) = repository();
    let (_second_scratch, second) = repository();
    let (mut watch, _received) =
        two_projects_read_before(&first, &second, Duration::from_secs(2)).await;

    watch.finish_scan(&first, Some(scan_with_branches(&["a"])));
    watch.finish_scan(&second, Some(scan_with_branches(&["b", "c"])));

    assert!(!watch.merge_log.has_reads_left_over());
}

#[tokio::test]
async fn a_round_with_merge_reads_left_over_asks_again_at_the_next_tick() {
    let (_first_scratch, first) = repository();
    let (_second_scratch, second) = repository();
    let (mut watch, _received) =
        two_projects_read_before(&first, &second, Duration::from_secs(2)).await;
    watch.scan_every_project();
    watch.finish_scan(&first, Some(scan_with_branches(&["a"])));
    watch.finish_scan(&second, Some(scan_with_branches(&["b", "c"])));
    for project in [&first, &second] {
        let watched = watch.projects.get_mut(project.as_path()).unwrap();
        watched.is_scanning = false;
        watched.scan_due = None;
    }

    watch.tick().await;

    assert!(watch.projects.values().all(|it| it.scan_due.is_some()));
    assert!(watch.projects.values().all(|it| it.merges_share_round));
}

/// A FIFO stands in for a git directory on a stalled mount: reading it waits.
#[test]
fn a_git_directory_that_cannot_be_read_holds_up_no_other_request() {
    let (_scratch, top) = repository();
    let stuck = top.join(".git/worktrees/stuck");
    std::fs::create_dir_all(&stuck).unwrap();
    let fifo = stuck.join("locked");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(made.success());
    let (answered, answer) = std::sync::mpsc::channel();
    let project = top.clone();
    let watching = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async move {
            let client = connect_in_process(DaemonSetup::default()).await.unwrap();
            client.watch_git(order_of(
                &project,
                vec![worktree(&project, "main", true)],
                true,
            ));
            let kind = client.folder_kind(project.clone()).await;
            answered.send(kind.is_ok()).unwrap();
        });
        // A later read of the FIFO blocks again, and dropping the runtime would wait on it.
        runtime.shutdown_background();
    });

    let got = answer.recv_timeout(Duration::from_secs(10));
    drop(std::fs::OpenOptions::new().write(true).open(&fifo).unwrap());
    watching.join().unwrap();

    assert_eq!(got, Ok(true));
}

#[tokio::test]
async fn a_row_wanted_again_hears_its_status_though_it_did_not_change() {
    let (_scratch, top) = repository();
    std::fs::write(top.join("new.txt"), "a\n").unwrap();
    let shown = worktree(&top, "main", true);
    let held_back = WatchedWorktree {
        is_wanted: false,
        ..shown.clone()
    };
    let mut watch = watching(order_of(&top, vec![shown.clone()], true)).await;
    watch.status_where(&top, |it| it.untracked == 1).await;

    watch
        .client
        .watch_git(order_of(&top, vec![held_back], true));
    watch.client.watch_git(order_of(&top, vec![shown], true));

    watch.status_where(&top, |it| it.untracked == 1).await;
}

fn relists(watch: &mut GitWatch) -> usize {
    std::mem::take(&mut watch.outbox)
        .into_iter()
        .filter(|event| matches!(event, GitStateEvent::WorktreesChanged { .. }))
        .count()
}

#[tokio::test]
async fn a_round_in_front_asks_for_a_list_where_a_worktree_was_added_or_locked_with_no_event() {
    let (_scratch, top) = repository();
    let (frames, _received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames, git_on_path(), None, Arc::default());
    watch
        .apply_order(order_of(&top, vec![worktree(&top, "main", true)], true))
        .await;
    let mut relists_at_a_round = async || {
        relists(&mut watch);
        watch.ticks = TICKS_PER_ROUND - 1;
        watch.tick().await;
        relists(&mut watch)
    };
    assert_eq!(relists_at_a_round().await, 0);

    let tree = linked_worktree(&top, "feature");
    assert_eq!(relists_at_a_round().await, 1);
    git_in(&top, &["worktree", "lock", tree.to_str().unwrap()]);
    assert_eq!(relists_at_a_round().await, 1);
    assert_eq!(relists_at_a_round().await, 0);
}

#[tokio::test]
async fn a_return_to_the_front_asks_for_a_list_where_a_worktree_was_added_behind_with_no_event() {
    let (_scratch, top) = repository();
    let (frames, _received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames, git_on_path(), None, Arc::default());
    let order = |is_frontmost| order_of(&top, vec![worktree(&top, "main", true)], is_frontmost);
    watch.apply_order(order(false)).await;
    linked_worktree(&top, "feature");
    relists(&mut watch);

    watch.apply_order(order(true)).await;

    assert_eq!(relists(&mut watch), 1);
}

#[tokio::test]
async fn a_round_tells_of_a_git_directory_gone_from_a_folder_that_stays_and_of_its_return() {
    let (_scratch, top) = repository();
    let (frames, _frames) = tokio::sync::mpsc::channel(64);
    let mut watch = GitWatch::new(frames, git_on_path(), None, Arc::default());
    let mut finished = watch.finished_reads.take().unwrap();
    watch
        .apply_order(order_of(&top, vec![worktree(&top, "main", true)], false))
        .await;
    let aside = top.join("git-aside");
    std::fs::rename(top.join(".git"), &aside).unwrap();
    relists(&mut watch);

    watch.check_git_directories().await;
    assert_eq!(relists(&mut watch), 1);
    assert!(watch.projects[&top].common.is_none());

    watch.check_git_directories().await;
    assert_eq!(relists(&mut watch), 0);

    std::fs::rename(&aside, top.join(".git")).unwrap();
    watch.check_git_directories().await;
    while watch.projects[&top].common.is_none() {
        let done = tokio::time::timeout(PATIENCE, finished.recv())
            .await
            .expect("the git directory was found in time")
            .unwrap();
        watch.finish(done).await;
    }
    assert!(relists(&mut watch) >= 1);
}
