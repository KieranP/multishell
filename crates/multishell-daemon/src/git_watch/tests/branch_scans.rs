use multishell_core::model::settings::GitStatusIndicator;

use super::*;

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
async fn an_order_asks_for_a_scan_when_a_branch_moved_and_not_when_a_row_was_shown_or_written() {
    let (_scratch, top) = repository();
    let tree = linked_worktree(&top, "work");
    let rows = vec![worktree(&top, "main", true), worktree(&tree, "work", false)];
    let (mut watch, _received) = watch_with_no_order();
    let mut order = order_of(&top, rows, true);
    apply(&mut watch, order.clone()).await;
    watch.start_scan(&top);
    settle(&mut watch).await;
    assert!(watch.projects[&top].scan_due.is_none());

    for (is_wanted, is_being_written) in [(false, false), (true, false), (true, true)] {
        let row = &mut order.projects[0].worktrees[1];
        (row.is_wanted, row.is_being_written) = (is_wanted, is_being_written);
        apply(&mut watch, order.clone()).await;
        assert!(watch.projects[&top].scan_due.is_none());
    }

    order.projects[0].worktrees[1].branch = Some("other".to_owned());
    apply(&mut watch, order).await;
    assert!(watch.projects[&top].scan_due.is_some());
}

#[tokio::test]
async fn behind_another_app_a_worktree_is_scanned_for_once_made_and_not_as_a_row_is_shown() {
    let (_scratch, top) = repository();
    let tree = linked_worktree(&top, "work");
    let (mut watch, _received) = watch_with_no_order();
    let mut order = order_of(&top, vec![worktree(&top, "main", true)], false);
    apply(&mut watch, order.clone()).await;
    watch.start_scan(&top);
    settle(&mut watch).await;

    let mut made = worktree(&tree, "work", false);
    made.is_being_written = true;
    order.projects[0].worktrees.push(made);
    apply(&mut watch, order.clone()).await;
    assert!(watch.projects[&top].scan_due.is_none());

    order.projects[0].worktrees[1].is_being_written = false;
    apply(&mut watch, order.clone()).await;
    assert!(watch.projects[&top].scan_due.is_some());
    watch.start_scan(&top);
    settle(&mut watch).await;

    order.projects[0].worktrees[1].is_wanted = false;
    apply(&mut watch, order).await;
    assert!(watch.projects[&top].scan_due.is_none());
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
async fn a_forced_branch_read_answers_after_the_merges_it_moved_are_sent() {
    let (_scratch, top) = repository();
    let tree = merged_worktree(&top);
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
    let (mut watch, _received) = watch_of_one_checkout(&top, false).await;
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

#[tokio::test]
async fn a_branch_scan_waits_for_one_of_the_watchs_four_slots() {
    let (_scratch, top) = repository();
    let (mut watch, _received) = watch_of_one_checkout(&top, false).await;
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
    let (mut watch, _received) = watch_with_no_order();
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
async fn a_scan_the_default_branch_setting_changed_under_tells_nothing_and_is_made_again() {
    let (_scratch, top) = repository();
    git_in(&top, &["branch", "develop"]);
    let (mut watch, _received) = watch_with_no_order();
    let detected = order_of(&top, vec![worktree(&top, "main", true)], true);
    let mut overridden = detected.clone();
    overridden.projects[0].default_branch_override = Some("develop".to_owned());
    apply(&mut watch, detected.clone()).await;
    watch.outbox.clear();

    watch.apply_order(overridden);
    let (reply, _asked) = oneshot::channel();
    watch.force_scan(&top, reply);
    watch.apply_order(detected);
    settle(&mut watch).await;

    let told: Vec<&GitStateEvent> = watch
        .outbox
        .iter()
        .filter(|event| matches!(event, GitStateEvent::Branches { .. }))
        .collect();
    assert_eq!(told, Vec::<&GitStateEvent>::new());
    assert_eq!(watch.default_branch_of(&top).unwrap().short_name, "main");
    assert_eq!(watch.askers_to_answer.len(), 1);
}

#[tokio::test]
async fn the_default_branch_moving_is_told_in_the_marks_of_each_worktree_with_no_read_of_it() {
    let (_scratch, top) = repository();
    let local = linked_worktree(&top, "local");
    let (mut watch, _received) = watch_with_no_order();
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
    assert!(!watch.status_log.is_reading(&local));
}

#[tokio::test]
async fn a_worktree_two_projects_list_is_counted_from_the_others_base_once_its_own_is_removed() {
    let ((_kept_scratch, kept), (_removed_scratch, removed)) = (repository(), repository());
    let shared = linked_worktree(&removed, "shared");
    let (mut watch, _received) = watch_with_no_order();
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
