use std::cell::Cell;
use std::os::unix::fs::OpenOptionsExt;
use std::time::Duration;

use multishell_core::model::settings::GitStatusIndicator;
use multishell_git::test_repository::{commit_file, git_in, linked_worktree, repository, try_git};
use multishell_git::{
    LocalBranch, MergeEvidence, StatusCounting, UpdateMethod, git_on_path,
    record_directory_from_git_file,
};
use multishell_test_support::rerun::{is_rerun, rerun_holding};
use multishell_test_support::scratch::scratch_dir;
use tokio::sync::mpsc::UnboundedReceiver;

use super::merge_read_log::MergeReadKey;
use super::merge_states::merge_bases;
use super::*;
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
            worktrees,
        }],
        counting: StatusCounting::default(),
        is_frontmost,
        ..GitWatchOrder::default()
    }
}

fn worktree_clashing_with_main(top: &Path) -> PathBuf {
    let tree = linked_worktree(top, "work");
    for (folder, text) in [(top, "from main\n"), (&tree, "from work\n")] {
        commit_file(folder, "clash.txt", text);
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
async fn a_project_first_ordered_behind_another_app_is_scanned_however_changes_are_counted() {
    let (_scratch, top) = repository();
    let order = GitWatchOrder {
        counting: StatusCounting {
            indicator: GitStatusIndicator::StagedOnly,
            ..StatusCounting::default()
        },
        ..order_of(&top, vec![worktree(&top, "main", true)], false)
    };

    let mut watch = watching(order).await;

    watch
        .until(|event| matches!(event, GitStateEvent::Branches { .. }).then_some(()))
        .await;
}

#[tokio::test]
async fn a_worktree_named_through_a_link_and_ordered_before_it_was_made_reads_what_is_written_there()
 {
    let (scratch, top) = repository();
    let link = scratch.path().join("link");
    std::os::unix::fs::symlink(top.parent().unwrap(), &link).unwrap();
    let tree = link.join("work");
    let being_made = WatchedWorktree {
        is_being_written: true,
        ..worktree(&tree, "work", false)
    };
    let main = worktree(&top, "main", true);
    let mut watch = watching(order_of(&top, vec![main.clone(), being_made], true)).await;
    watch.status_where(&top, |_| true).await;
    linked_worktree(&top, "work");
    let made = worktree(&tree, "work", false);
    watch
        .client
        .watch_git(order_of(&top, vec![main, made], true));
    watch
        .status_where(&tree, |status| status.is_clean_and_in_sync())
        .await;
    watch.sees_within(Duration::from_secs(2), |_| false).await;

    std::fs::write(tree.join("new.txt"), "a\n").unwrap();

    watch
        .status_where(&tree, |status| status.untracked == 1)
        .await;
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
    commit_file(&top, "a.txt", "x\n");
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
    commit_file(&top, ".gitignore", "node_modules/\n");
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
    let behind = |is_read_behind: bool| GitWatchOrder {
        read_behind: is_read_behind.then(|| tree.clone()),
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

    let detected = watch
        .until(|event| match event {
            GitStateEvent::Branches {
                default_branch: Some(found),
                detected_default_branch,
                ..
            } => (found.short_name == "develop").then_some(detected_default_branch),
            _ => None,
        })
        .await;
    assert_eq!(detected.as_deref(), Some("main"));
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
    let mut watch = GitWatch::new(frames, git_on_path(), Arc::default());
    let worktrees = vec![
        worktree(&top, "main", true),
        worktree(&top.join("a"), "a", false),
    ];
    apply(&mut watch, order_of(&top, worktrees, true)).await;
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
    let mut watch = GitWatch::new(frames, git_on_path(), Arc::default());
    apply(
        &mut watch,
        order_of(&top, vec![worktree(&top, "main", true)], false),
    )
    .await;
    watch.start_scan(&top);
    let (reply, _answer) = oneshot::channel();
    watch.force_scan(&top, reply);

    let first = finished_within(&mut watch, PATIENCE).await.unwrap();
    watch.finish(first);
    let answered_by_the_first = watch.askers_to_answer.len();
    let second = finished_within(&mut watch, PATIENCE).await.unwrap();
    watch.finish(second);

    assert_eq!(answered_by_the_first, 0);
    assert_eq!(watch.askers_to_answer.len(), 1);
}

#[test]
fn changes_gather_for_the_next_read_until_a_whole_read_covers_them() {
    let mut pending = Pending::Paths(HashSet::from([PathBuf::from("a")]));
    pending.add(Pending::Paths(HashSet::from([
        PathBuf::from("b"),
        PathBuf::from("a"),
    ])));
    assert_eq!(
        pending,
        Pending::Paths(HashSet::from([PathBuf::from("a"), PathBuf::from("b")]))
    );
    pending.add(Pending::Everything);
    assert_eq!(pending, Pending::Everything);
    pending.add(Pending::Paths(HashSet::from([PathBuf::from("c")])));
    assert_eq!(pending, Pending::Everything);
}

#[tokio::test]
async fn a_project_created_after_its_first_watch_reports_new_worktrees() {
    let scratch = scratch_dir("git");
    let top = scratch.path().join("later");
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
    let mut watch = GitWatch::new(frames, git_on_path(), Arc::default());
    watch.git = None;
    apply(
        &mut watch,
        order_of(&top, vec![worktree(&top, "main", true)], true),
    )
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
    if !is_rerun() {
        return rerun_holding(&held, test);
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

    let (mut is_listed_again, mut has_status) = (false, false);
    watch
        .until(|event| {
            match event {
                GitStateEvent::WorktreesChanged { project } => is_listed_again |= project == top,
                GitStateEvent::Status { worktree, .. } => has_status |= worktree == top,
                _ => {}
            }
            (is_listed_again && has_status).then_some(())
        })
        .await;
}

#[tokio::test]
async fn a_git_gone_since_it_was_found_stays_in_use() {
    let (frames, _received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames, None, Arc::default());

    watch.adopt_git(git_on_path());
    watch.adopt_git(None);

    assert_eq!(watch.git, git_on_path());
}

/// The branches pushed and whether a fetch came before.
async fn next_service_branches(watch: &mut Watching) -> (Vec<String>, bool) {
    watch
        .until(|event| match event {
            GitStateEvent::ServiceBranches {
                branches,
                follows_fetch,
                ..
            } => Some((
                branches.unwrap().upstreams.into_keys().collect(),
                follows_fetch,
            )),
            _ => None,
        })
        .await
}

#[tokio::test]
async fn every_scan_tells_what_the_services_are_asked_by_and_once_of_a_fetch_before_it() {
    let (scratch, top) = repository();
    let remote = scratch.path().join("remote.git");
    let remote = remote.to_str().unwrap();
    git_in(&top, &["clone", "-q", "--bare", ".", remote]);
    git_in(&top, &["remote", "add", "origin", remote]);
    git_in(&top, &["push", "-q", "-u", "origin", "main"]);
    let mut watch = watching(order_of(&top, vec![worktree(&top, "main", true)], true)).await;
    let pushed = vec!["main".to_owned()];
    let first = next_service_branches(&mut watch).await;

    watch.client.read_branches(top.clone()).await.unwrap();
    let unmoved = next_service_branches(&mut watch).await;
    watch.client.fetch(top.clone()).await.unwrap();
    watch.client.read_branches(top.clone()).await.unwrap();
    let mut after_the_fetch = next_service_branches(&mut watch).await;
    while !after_the_fetch.1 {
        after_the_fetch = next_service_branches(&mut watch).await;
    }
    watch.client.read_branches(top.clone()).await.unwrap();
    let past_it = next_service_branches(&mut watch).await;

    assert_eq!(first, (pushed.clone(), false));
    assert_eq!(unmoved, (pushed.clone(), false));
    assert_eq!(after_the_fetch, (pushed.clone(), true));
    assert_eq!(past_it, (pushed, false));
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
        |(folder, row): (&PathBuf, &Row)| !row.is_watched || watch.log.is_reading(folder);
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
            let reads = watch.finished_reads.as_mut().unwrap();
            match reads.recv().await? {
                own_branches @ Finished::OwnBranches { .. } => watch.finish(own_branches),
                finished => return Some(finished),
            }
        }
    };
    tokio::time::timeout(wait, awaited).await.ok().flatten()
}

#[tokio::test]
async fn a_status_read_waits_for_one_of_the_watchs_eight_slots() {
    let (_scratch, top) = repository();
    let (frames, _received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames, git_on_path(), Arc::default());
    apply(
        &mut watch,
        order_of(&top, vec![worktree(&top, "main", true)], false),
    )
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

thread_local! {
    static ASLEEP: Cell<Duration> = const { Cell::new(Duration::ZERO) };
}

fn clock_counting_sleep() -> ContinuousInstant {
    ContinuousInstant::now() + ASLEEP.get()
}

#[tokio::test]
async fn a_read_held_back_for_a_slow_one_begins_at_the_first_tick_after_the_machine_slept() {
    let (_scratch, top) = repository();
    let (frames, _received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames, git_on_path(), Arc::default());
    watch.clock = clock_counting_sleep;
    apply(
        &mut watch,
        order_of(&top, vec![worktree(&top, "main", true)], true),
    )
    .await;
    let slow = Duration::from_secs(60);
    watch.log.remember(&top, slow, clock_counting_sleep());
    watch.ask_for_read(&top, Pending::Everything, true);
    watch.start_due_work();
    assert!(!watch.log.is_reading(&top));

    ASLEEP.set(Duration::from_secs(8 * 3600));
    watch.tick();
    while watch.projects[&top].holds_reads() {
        let done = finished_within(&mut watch, PATIENCE).await;
        watch.finish(done.expect("the project was looked at in time"));
    }

    assert!(watch.log.is_reading(&top));
}

#[tokio::test]
async fn a_branch_scan_waits_for_one_of_the_watchs_four_slots() {
    let (_scratch, top) = repository();
    let (frames, _received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames, git_on_path(), Arc::default());
    apply(
        &mut watch,
        order_of(&top, vec![worktree(&top, "main", true)], false),
    )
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
async fn a_return_to_the_front_or_a_change_in_the_git_directory_forgets_what_git_said_it_ignores() {
    let (_scratch, top) = repository();
    let (frames, _received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames, git_on_path(), Arc::default());
    let order = |is_frontmost| order_of(&top, vec![worktree(&top, "main", true)], is_frontmost);
    apply(&mut watch, order(false)).await;
    let verdicts = watch.rows[&top].ignore.clone();
    let ignored = PathBuf::from("node_modules");
    let learn = || {
        verdicts.with(|it| {
            it.record(
                std::slice::from_ref(&ignored),
                &HashSet::from([ignored.clone()]),
            );
        });
    };
    let verdict = || verdicts.with(|it| it.is_ignored(&ignored));

    learn();
    watch.take_batch(WatcherBatch::Changed(vec![
        top.join("node_modules/package"),
    ]));
    assert_eq!(verdict(), Some(true));
    watch.take_batch(WatcherBatch::Changed(vec![top.join(".git/index")]));
    assert_eq!(verdict(), None);

    learn();
    apply(&mut watch, order(true)).await;
    assert_eq!(verdict(), None);
}

fn resolve_as_on_a_share(folder: &Path) -> ResolvedFolder {
    ResolvedFolder {
        is_on_shared_volume: folder.ends_with("on-a-share"),
        ..resolve_folder(folder)
    }
}

#[tokio::test]
async fn between_rounds_a_tick_reads_a_worktree_on_a_share_and_none_on_a_local_disk() {
    let (_scratch, top) = repository();
    let on_a_share = linked_worktree(&top, "on-a-share");
    let (frames, _received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames, git_on_path(), Arc::default());
    watch.resolve_folder = resolve_as_on_a_share;
    let worktrees = vec![
        worktree(&top, "main", true),
        worktree(&on_a_share, "on-a-share", false),
    ];
    apply(&mut watch, order_of(&top, worktrees, true)).await;
    for row in watch.rows.values_mut() {
        (row.pending, row.due) = (Pending::Nothing, None);
    }

    watch.ticks = 0;
    watch.tick();

    assert_eq!(watch.rows[&on_a_share].pending, Pending::Everything);
    assert_eq!(watch.rows[&top].pending, Pending::Nothing);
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

/// Two projects whose branches were each read before at a known cost, the
/// round their first order began already over.
async fn two_projects_read_before(
    first: &Path,
    second: &Path,
    budget: Duration,
) -> (GitWatch, mpsc::Receiver<Frame>) {
    let (frames, received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames, git_on_path(), Arc::default());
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
        worktrees: vec![
            worktree(second, "main", true),
            worktree(&second.join("b"), "b", false),
            worktree(&second.join("c"), "c", false),
        ],
    });
    apply(&mut watch, order).await;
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

    watch.tick();

    assert!(watch.projects.values().all(|it| it.scan_due.is_some()));
    assert!(watch.projects.values().all(|it| it.merges_share_round));
}

/// Opened to write, so a reader of `fifo` waits until it is dropped. Without
/// `NONBLOCK` the opening itself waits for a reader, and for ever.
fn held_open_once_read(fifo: &Path) -> std::fs::File {
    let deadline = std::time::Instant::now() + PATIENCE;
    loop {
        let opened = std::fs::OpenOptions::new()
            .write(true)
            .custom_flags(rustix::fs::OFlags::NONBLOCK.bits().cast_signed())
            .open(fifo);
        match opened {
            Ok(file) => return file,
            Err(error) if std::time::Instant::now() > deadline => {
                panic!("nothing read the FIFO in time: {error}")
            }
            Err(_) => std::thread::sleep(Duration::from_millis(5)),
        }
    }
}

/// A FIFO stands in for a git directory on a stalled mount: reading it waits.
#[test]
fn a_git_directory_that_cannot_be_read_holds_up_no_other_request() {
    let (_scratch, top) = repository();
    let stalled = StalledFile::among_records_of(&top);
    let (answered, answer) = std::sync::mpsc::channel();
    let (stick, is_stuck) = tokio::sync::oneshot::channel();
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
            is_stuck.await.unwrap();
            let kind = client.folder_kind(project.clone()).await;
            answered.send(kind.is_ok()).unwrap();
        });
        // A later read of the FIFO blocks again, and dropping the runtime would wait on it.
        runtime.shutdown_background();
    });

    let held_open = held_open_once_read(&stalled.0);
    stick.send(()).unwrap();
    let got = answer.recv_timeout(Duration::from_secs(10));
    drop(held_open);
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

#[tokio::test]
async fn a_read_due_as_another_app_comes_in_front_is_left_for_the_return() {
    let (_scratch, top) = repository();
    let (frames, _received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames, git_on_path(), Arc::default());
    let order = |is_frontmost| order_of(&top, vec![worktree(&top, "main", true)], is_frontmost);
    apply(&mut watch, order(true)).await;
    watch.log.invalidate();
    watch.ask_for_read(&top, Pending::Everything, false);

    apply(&mut watch, order(false)).await;
    watch.start_due_work();
    settle(&mut watch).await;
    assert_eq!(watch.log.next_due(&top), None);
    assert_eq!(watch.rows[&top].due, None);

    apply(&mut watch, order(true)).await;
    assert!(watch.log.next_due(&top).is_some());
}

#[tokio::test]
async fn a_missing_project_is_asked_no_git_by_a_round_or_on_request_until_it_is_back() {
    let (scratch, top) = repository();
    let (frames, _received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames, git_on_path(), Arc::default());
    let order = order_of(&top, vec![worktree(&top, "main", true)], true);
    apply(&mut watch, order).await;
    watch.log.invalidate();
    let away = scratch.path().join("away");
    std::fs::rename(&top, &away).unwrap();
    watch.tick();
    settle(&mut watch).await;
    assert!(watch.projects[&top].is_missing);

    watch.read_everything();
    let (status_reply, status) = oneshot::channel();
    watch.force_read(&top, status_reply);
    let (scan_reply, _scanned) = oneshot::channel();
    watch.force_scan(&top, scan_reply);
    watch.start_due_work();

    assert!(!watch.log.is_reading(&top));
    assert!(!watch.projects[&top].is_scanning);
    assert_eq!(status.await, Ok(None));
    assert_eq!(watch.askers_to_answer.len(), 1);

    std::fs::rename(&away, &top).unwrap();
    watch.tick();
    settle(&mut watch).await;
    watch.start_due_work();
    settle(&mut watch).await;
    assert!(watch.log.next_due(&top).is_some());
    assert!(watch.projects[&top].scan.is_some());
}

fn default_branch_at(short_name: &str, tip: &str) -> Option<(BranchScan, PublishedBranches)> {
    let (mut scan, published) = scan_with_branches(&[]);
    scan.default_branch = Some(multishell_git::DefaultBranch {
        short_name: short_name.to_owned(),
        name_without_remote: "main".to_owned(),
        tip: tip.to_owned(),
        full_name: format!("refs/{short_name}"),
    });
    Some((scan, published))
}

#[tokio::test]
async fn a_default_branch_reads_again_the_rows_counted_ahead_of_it_and_none_as_its_tip_moves() {
    let (_scratch, top) = repository();
    let pushed = linked_worktree(&top, "pushed");
    let local = linked_worktree(&top, "local");
    let (frames, _received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames, git_on_path(), Arc::default());
    let worktrees = vec![
        worktree(&pushed, "pushed", false),
        worktree(&local, "local", false),
    ];
    apply(&mut watch, order_of(&top, worktrees, true)).await;
    watch.finish_scan(&top, default_branch_at("main", "first-tip"));
    let status = watch.rows.get_mut(&pushed).unwrap().reported.as_mut();
    status.unwrap().upstream = Some("origin/pushed".to_owned());
    let mut read_after = |scan| {
        for row in watch.rows.values_mut() {
            (row.pending, row.due) = (Pending::Nothing, None);
        }
        watch.finish_scan(&top, scan);
        let rows = watch.rows.iter();
        rows.filter(|(_, row)| row.pending == Pending::Everything)
            .map(|(folder, _)| folder.clone())
            .collect::<Vec<_>>()
    };

    assert!(read_after(default_branch_at("main", "moved-tip")).is_empty());
    let read = read_after(default_branch_at("origin/main", "moved-tip"));
    assert_eq!(read, [local]);
}

#[tokio::test]
async fn a_status_read_that_ends_while_its_tree_is_written_is_not_told_and_paces_nothing() {
    let (_scratch, top) = repository();
    let (frames, _received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames, git_on_path(), Arc::default());
    let order = |is_being_written| {
        let row = WatchedWorktree {
            is_being_written,
            ..worktree(&top, "main", true)
        };
        order_of(&top, vec![row], true)
    };
    apply(&mut watch, order(false)).await;
    std::fs::write(top.join("new.txt"), "a\n").unwrap();
    watch.log.invalidate();
    watch.outbox.clear();
    watch.ask_for_read(&top, Pending::Everything, false);
    watch.start_due_work();
    assert!(watch.log.is_reading(&top));
    let tells_status = |watch: &GitWatch| {
        let mut events = watch.outbox.iter();
        events.any(|event| matches!(event, GitStateEvent::Status { .. }))
    };

    watch.ask_for_read(&top, Pending::Everything, false);
    apply(&mut watch, order(true)).await;
    watch.start_due_work();
    assert!(!watch.log.is_reading(&top));
    assert_eq!(watch.log.next_due(&top), None);
    assert!(!tells_status(&watch));

    watch.apply_order(order(false));
    watch.start_due_work();
    assert!(watch.log.is_reading(&top));
    settle(&mut watch).await;
    assert!(tells_status(&watch));
}

#[tokio::test]
async fn the_default_branch_moving_is_told_in_the_marks_of_each_worktree_with_no_read_of_it() {
    let (_scratch, top) = repository();
    let local = linked_worktree(&top, "local");
    let (frames, _received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames, git_on_path(), Arc::default());
    let worktrees = vec![worktree(&local, "local", false)];
    apply(&mut watch, order_of(&top, worktrees, true)).await;
    watch.finish_scan(&top, default_branch_at("main", "first-tip"));
    watch.start_due_work();
    settle(&mut watch).await;
    let before = watch.rows[&local].reported.clone().unwrap();
    watch.outbox.clear();
    let told = |watch: &mut GitWatch| {
        let events = std::mem::take(&mut watch.outbox).into_iter();
        let statuses = events.filter_map(|event| match event {
            GitStateEvent::Status { status, .. } => Some(status),
            _ => None,
        });
        statuses.collect::<Vec<_>>()
    };

    watch.finish_scan(&top, default_branch_at("main", "moved-tip"));
    let moved = told(&mut watch);
    watch.finish_scan(&top, default_branch_at("main", "moved-tip"));

    assert_eq!(moved.len(), 1);
    assert_ne!(moved[0].marks.contents, before.marks.contents);
    assert_eq!(moved[0].marks.listing, before.marks.listing);
    assert!(told(&mut watch).is_empty());
    assert!(!watch.log.is_reading(&local));
}

#[tokio::test]
async fn a_worktree_two_projects_list_is_counted_from_the_others_base_once_its_own_is_removed() {
    let ((_kept_scratch, kept), (_removed_scratch, removed)) = (repository(), repository());
    let shared = linked_worktree(&removed, "shared");
    let (frames, _received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames, git_on_path(), Arc::default());
    let listing_it = |project: &Path| {
        let worktrees = vec![
            worktree(project, "main", true),
            worktree(&shared, "shared", false),
        ];
        order_of(project, worktrees, true)
    };
    let mut both = listing_it(&removed);
    both.projects.extend(listing_it(&kept).projects);
    apply(&mut watch, both).await;

    apply(&mut watch, listing_it(&kept)).await;
    watch.finish_scan(&kept, default_branch_at("main", "tip"));
    for row in watch.rows.values_mut() {
        (row.pending, row.due) = (Pending::Nothing, None);
    }
    watch.finish_scan(&kept, default_branch_at("origin/main", "tip"));

    assert_eq!(watch.rows[&shared].pending, Pending::Everything);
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
    let mut watch = GitWatch::new(frames, git_on_path(), Arc::default());
    apply(
        &mut watch,
        order_of(&top, vec![worktree(&top, "main", true)], true),
    )
    .await;
    let mut relists_at_a_round = async || {
        relists(&mut watch);
        watch.ticks = TICKS_PER_ROUND - 1;
        watch.tick();
        settle(&mut watch).await;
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
    let mut watch = GitWatch::new(frames, git_on_path(), Arc::default());
    let order = |is_frontmost| order_of(&top, vec![worktree(&top, "main", true)], is_frontmost);
    apply(&mut watch, order(false)).await;
    linked_worktree(&top, "feature");
    relists(&mut watch);

    apply(&mut watch, order(true)).await;

    assert_eq!(relists(&mut watch), 1);
}

#[tokio::test]
async fn a_round_tells_of_a_git_directory_gone_from_a_folder_that_stays_and_of_its_return() {
    let (_scratch, top) = repository();
    let (frames, _received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames, git_on_path(), Arc::default());
    let order = order_of(&top, vec![worktree(&top, "main", true)], false);
    apply(&mut watch, order).await;
    let aside = top.join("git-aside");
    let mut relists_at_a_round = async || {
        relists(&mut watch);
        watch.ticks = TICKS_PER_ROUND - 1;
        watch.tick();
        settle(&mut watch).await;
        (relists(&mut watch), watch.projects[&top].common.is_some())
    };

    std::fs::rename(top.join(".git"), &aside).unwrap();
    assert_eq!(relists_at_a_round().await, (1, false));
    assert_eq!(relists_at_a_round().await, (0, false));

    std::fs::rename(&aside, top.join(".git")).unwrap();
    assert_eq!(relists_at_a_round().await, (1, true));
}

/// A FIFO stands in for a file on a mount that has stopped answering: reading it waits until this
/// goes, as the runtime waits on the thread that reads.
struct StalledFile(PathBuf);

impl StalledFile {
    fn at(path: PathBuf) -> StalledFile {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let made = std::process::Command::new("mkfifo")
            .arg(&path)
            .status()
            .unwrap();
        assert!(made.success());
        StalledFile(path)
    }

    fn among_records_of(top: &Path) -> StalledFile {
        StalledFile::at(top.join(".git/worktrees/stuck/locked"))
    }
}

impl Drop for StalledFile {
    fn drop(&mut self) {
        let let_go = self.0.with_extension("let-go");
        if std::fs::rename(&self.0, &let_go).is_err() {
            return;
        }
        // A reader just woken can miss the end of one writer, so one comes after another until
        // opening the FIFO is refused, no reader being left.
        while std::fs::OpenOptions::new()
            .write(true)
            .custom_flags(rustix::fs::OFlags::NONBLOCK.bits().cast_signed())
            .open(&let_go)
            .is_ok()
        {
            std::thread::sleep(Duration::from_millis(1));
        }
        let _already_gone = std::fs::remove_file(&let_go);
    }
}

fn order_of_both(first: &Path, second: &Path) -> GitWatchOrder {
    let mut order = order_of(first, vec![worktree(first, "main", true)], true);
    let second = order_of(second, vec![worktree(second, "main", true)], true);
    order.projects.extend(second.projects);
    order
}

#[tokio::test]
async fn a_project_not_answering_at_its_first_look_leaves_another_projects_state_moving() {
    let (_stalled_scratch, stalled) = repository();
    let (_scratch, answering) = repository();
    let _stall = StalledFile::among_records_of(&stalled);
    let mut watch = watching(order_of_both(&stalled, &answering)).await;
    watch.status_where(&answering, |it| it.untracked == 0).await;

    std::fs::write(answering.join("new.txt"), "a\n").unwrap();

    watch.status_where(&answering, |it| it.untracked == 1).await;
}

#[tokio::test]
async fn a_project_that_stops_answering_holds_its_own_reads_alone_until_it_answers_again() {
    let (_stalled_scratch, stalled) = repository();
    let (_scratch, answering) = repository();
    let mut watch = watching(order_of_both(&stalled, &answering)).await;
    for top in [&stalled, &answering] {
        watch.client.read_status(top.clone()).await.unwrap();
        watch.client.read_branches(top.clone()).await.unwrap();
    }

    let stall = StalledFile::among_records_of(&stalled);
    tokio::time::sleep(Duration::from_secs(1)).await;
    std::fs::write(stalled.join("held.txt"), "a\n").unwrap();
    std::fs::write(answering.join("new.txt"), "a\n").unwrap();

    watch.status_where(&answering, |it| it.untracked == 1).await;
    let is_of_the_stalled = |event: &GitStateEvent| {
        matches!(event, GitStateEvent::Status { worktree, status }
            if *worktree == stalled && status.untracked == 1)
    };
    assert!(
        !watch
            .sees_within(Duration::from_secs(2), is_of_the_stalled)
            .await
    );
    drop(stall);
    watch.status_where(&stalled, |it| it.untracked == 1).await;
}

fn resolve_once_not_stalled(folder: &Path) -> ResolvedFolder {
    let _once_let_go = std::fs::read(folder.join("stalled"));
    resolve_folder(folder)
}

#[tokio::test]
async fn a_worktree_folder_that_does_not_answer_is_not_armed_and_leaves_the_others_read() {
    let (scratch, top) = repository();
    let elsewhere = scratch.path().join("elsewhere");
    let stall = StalledFile::at(elsewhere.join("stalled"));
    let (frames, _received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames, git_on_path(), Arc::default());
    watch.resolve_folder = resolve_once_not_stalled;
    let worktrees = vec![
        worktree(&top, "main", true),
        worktree(&elsewhere, "other", false),
    ];

    watch.apply_order(order_of(&top, worktrees, true));
    while watch.projects[&top].holds_reads() || !watch.rows[&top].is_watched {
        let done = finished_within(&mut watch, PATIENCE).await;
        watch.finish(done.expect("the answering folder was resolved in time"));
    }
    watch.start_due_work();

    assert!(watch.log.is_reading(&top));
    assert!(!watch.log.is_reading(&elsewhere));
    drop(stall);
    settle(&mut watch).await;
    watch.start_due_work();
    assert!(watch.log.is_reading(&elsewhere));
}

#[tokio::test]
async fn a_worktree_added_between_a_projects_look_and_its_arming_asks_for_a_list() {
    let (_scratch, top) = repository();
    let (frames, _received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames, git_on_path(), Arc::default());
    watch.apply_order(order_of(&top, vec![worktree(&top, "main", true)], false));
    while !watch.projects[&top].has_been_looked_at {
        let done = finished_within(&mut watch, PATIENCE).await;
        watch.finish(done.expect("the project was looked at in time"));
    }
    linked_worktree(&top, "feature");
    relists(&mut watch);

    settle(&mut watch).await;

    assert_eq!(relists(&mut watch), 1);
}

#[tokio::test]
async fn a_change_made_while_the_watcher_was_slow_to_arm_is_read_for_once_it_is() {
    let (_scratch, top) = repository();
    let (frames, _received) = mpsc::channel(16);
    let mut watch = GitWatch::new(frames, git_on_path(), Arc::default());
    let order = order_of(&top, vec![worktree(&top, "main", true)], true);
    apply(&mut watch, order).await;
    let armed = NewlyWatched {
        worktrees: vec![top.clone()],
        projects: vec![top.clone()],
    };
    watch.rows.get_mut(&top).unwrap().pending = Pending::Nothing;
    let project = watch.projects.get_mut(&top).unwrap();
    (project.is_scanning, project.scan_due) = (false, None);

    watch.finish(Finished::Armed(armed));

    assert_eq!(watch.rows[&top].pending, Pending::Everything);
    assert!(watch.projects[&top].scan_due.is_some());
}
