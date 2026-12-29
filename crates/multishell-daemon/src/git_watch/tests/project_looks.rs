use multishell_test_support::scratch::scratch_dir;

use super::*;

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
    watch.sees_within(Duration::from_secs(2), |_| false).await;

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
async fn a_missing_project_is_asked_no_git_by_a_round_or_on_request_until_it_is_back() {
    let (scratch, top) = repository();
    let (mut watch, _received) = watch_of_one_checkout(&top, true).await;
    watch.status_log.invalidate();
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

    assert!(!watch.status_log.is_reading(&top));
    assert!(!watch.projects[&top].is_scanning);
    assert_eq!(status.await, Ok(None));
    assert_eq!(watch.askers_to_answer.len(), 1);

    std::fs::rename(&away, &top).unwrap();
    watch.tick();
    settle(&mut watch).await;
    watch.start_due_work();
    settle(&mut watch).await;
    assert!(watch.status_log.next_due(&top).is_some());
    assert!(watch.projects[&top].scan.is_some());
}

#[tokio::test]
async fn a_round_tells_of_a_git_directory_gone_from_a_folder_that_stays_and_of_its_return() {
    let (_scratch, top) = repository();
    let (mut watch, _received) = watch_of_one_checkout(&top, false).await;
    let aside = top.join("git-aside");
    let mut relists_at_a_round = async || {
        relists(&mut watch);
        watch.ticks = TICKS_PER_ROUND - 1;
        watch.tick();
        settle(&mut watch).await;
        (
            relists(&mut watch),
            watch.projects[&top].common_directory.is_some(),
        )
    };

    std::fs::rename(top.join(".git"), &aside).unwrap();
    assert_eq!(relists_at_a_round().await, (1, false));
    assert_eq!(relists_at_a_round().await, (0, false));

    std::fs::rename(&aside, top.join(".git")).unwrap();
    assert_eq!(relists_at_a_round().await, (1, true));
}
