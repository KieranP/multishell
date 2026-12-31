use std::cell::Cell;

use multishell_core::model::settings::GitStatusIndicator;
use multishell_git::test_repository::commit_file;

use super::*;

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
    commit_file(&top, ".gitignore", "node_modules/\n");
    std::fs::create_dir_all(top.join("node_modules/pkg")).unwrap();
    let (mut watch, _received) = watch_of_one_checkout(&top, true).await;

    for (changed, is_read) in [("node_modules/pkg", false), ("seen.txt", true)] {
        let changes = Pending::Paths(HashSet::from([PathBuf::from(changed)]));
        watch.start_read(&top, changes, None);

        let read = loop {
            let finished = finished_within(&mut watch, PATIENCE).await.unwrap();
            if let Finished::Status { read, .. } = finished {
                break read;
            }
            watch.finish(finished);
        };
        assert_eq!(read.is_some(), is_read, "{changed}");
    }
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
async fn a_counting_setting_changed_behind_another_app_recounts_the_badges_shown_once() {
    let (_scratch, top) = repository();
    std::fs::write(top.join("new.txt"), "a\n").unwrap();
    let ordered = |indicator: GitStatusIndicator, is_frontmost: bool| GitWatchOrder {
        counting: StatusCounting {
            indicator,
            ..StatusCounting::default()
        },
        ..order_of(&top, vec![worktree(&top, "main", true)], is_frontmost)
    };
    let every_change = StatusCounting::default().indicator;
    let mut watch = watching(ordered(every_change, true)).await;
    watch
        .status_where(&top, |status| status.insertions == 1)
        .await;
    watch.client.watch_git(ordered(every_change, false));

    watch
        .client
        .watch_git(ordered(GitStatusIndicator::StagedOnly, false));

    watch
        .status_where(&top, |status| status.insertions == 0)
        .await;
    std::fs::write(top.join("staged.txt"), "a\n").unwrap();
    git_in(&top, &["add", "staged.txt"]);
    let is_any_status = |event: &GitStateEvent| matches!(event, GitStateEvent::Status { .. });
    assert!(
        !watch
            .sees_within(Duration::from_secs(2), is_any_status)
            .await
    );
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

const REMAKING_SETTLED: Duration = Duration::from_secs(2);

#[tokio::test]
async fn an_edit_in_a_worktree_removed_and_added_again_at_once_reads_its_status() {
    let (_scratch, top) = repository();
    let tree = linked_worktree(&top, "work");
    let worktrees = vec![worktree(&top, "main", true), worktree(&tree, "work", false)];
    let mut watch = watching(order_of(&top, worktrees, true)).await;
    watch
        .status_where(&tree, |status| status.is_clean_and_in_sync())
        .await;

    let folder = tree.to_str().unwrap();
    git_in(&top, &["worktree", "remove", folder]);
    git_in(&top, &["worktree", "add", "-q", folder, "work"]);
    tokio::time::sleep(REMAKING_SETTLED).await;
    std::fs::write(tree.join("new.txt"), "a\n").unwrap();

    watch
        .status_where(&tree, |status| status.untracked == 1)
        .await;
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
async fn a_status_read_waits_for_one_of_the_watchs_eight_slots() {
    let (_scratch, top) = repository();
    let (mut watch, _received) = watch_of_one_checkout(&top, false).await;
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
    let (mut watch, _received) = watch_with_no_order();
    watch.clock = clock_counting_sleep;
    apply(
        &mut watch,
        order_of(&top, vec![worktree(&top, "main", true)], true),
    )
    .await;
    let slow = Duration::from_secs(60);
    watch
        .status_log
        .remember(&top, slow, clock_counting_sleep());
    watch.ask_for_read(&top, Pending::Everything, AskTiming::OnceSettled);
    watch.start_due_work();
    assert!(!watch.status_log.is_reading(&top));

    ASLEEP.set(Duration::from_secs(8 * 3600));
    watch.tick();
    while watch.projects[&top].holds_reads() {
        let done = finished_within(&mut watch, PATIENCE).await;
        watch.finish(done.expect("the project was looked at in time"));
    }

    assert!(watch.status_log.is_reading(&top));
}

#[tokio::test]
async fn a_return_to_the_front_or_a_change_in_the_git_directory_forgets_what_git_said_it_ignores() {
    let (_scratch, top) = repository();
    let (mut watch, _received) = watch_with_no_order();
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
    let (mut watch, _received) = watch_with_no_order();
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
    let (mut watch, _received) = watch_with_no_order();
    let order = |is_frontmost| order_of(&top, vec![worktree(&top, "main", true)], is_frontmost);
    apply(&mut watch, order(true)).await;
    watch.status_log.invalidate();
    watch.ask_for_read(&top, Pending::Everything, AskTiming::AtOnce);

    apply(&mut watch, order(false)).await;
    watch.start_due_work();
    settle(&mut watch).await;
    assert_eq!(watch.status_log.next_due(&top), None);
    assert_eq!(watch.rows[&top].due, None);

    apply(&mut watch, order(true)).await;
    assert!(watch.status_log.next_due(&top).is_some());
}

#[tokio::test]
async fn a_status_read_that_ends_while_its_tree_is_written_is_not_told_and_paces_nothing() {
    let (_scratch, top) = repository();
    let (mut watch, _received) = watch_with_no_order();
    let order = |is_being_written| {
        let row = WatchedWorktree {
            is_being_written,
            ..worktree(&top, "main", true)
        };
        order_of(&top, vec![row], true)
    };
    apply(&mut watch, order(false)).await;
    std::fs::write(top.join("new.txt"), "a\n").unwrap();
    watch.status_log.invalidate();
    watch.outbox.clear();
    watch.ask_for_read(&top, Pending::Everything, AskTiming::AtOnce);
    watch.start_due_work();
    assert!(watch.status_log.is_reading(&top));
    let tells_status = |watch: &GitWatch| {
        let mut events = watch.outbox.iter();
        events.any(|event| matches!(event, GitStateEvent::Status { .. }))
    };

    watch.ask_for_read(&top, Pending::Everything, AskTiming::AtOnce);
    apply(&mut watch, order(true)).await;
    watch.start_due_work();
    assert!(!watch.status_log.is_reading(&top));
    assert_eq!(watch.status_log.next_due(&top), None);
    assert!(!tells_status(&watch));

    watch.apply_order(order(false));
    watch.start_due_work();
    assert!(watch.status_log.is_reading(&top));
    settle(&mut watch).await;
    assert!(tells_status(&watch));
}

#[tokio::test]
async fn a_change_made_while_the_watcher_was_slow_to_arm_is_read_for_once_it_is() {
    let (_scratch, top) = repository();
    let (mut watch, _received) = watch_of_one_checkout(&top, true).await;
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
