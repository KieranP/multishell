use super::*;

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
async fn a_branch_left_again_after_a_return_to_it_asks_for_a_list_again() {
    let (_scratch, top) = repository();
    git_in(&top, &["branch", "elsewhere"]);
    let (mut watch, _received) = watch_of_one_checkout(&top, true).await;
    relists(&mut watch);
    let mut relists_once_on = async |branch: &str| {
        git_in(&top, &["checkout", "-q", branch]);
        let (reply, _read) = oneshot::channel();
        watch.force_read(&top, reply);
        settle(&mut watch).await;
        relists(&mut watch)
    };

    assert_eq!(relists_once_on("elsewhere").await, 1);
    assert_eq!(relists_once_on("elsewhere").await, 0);
    assert_eq!(relists_once_on("main").await, 0);
    assert_eq!(relists_once_on("elsewhere").await, 1);
}

#[tokio::test]
async fn a_round_in_front_asks_for_a_list_where_a_worktree_was_added_or_locked_with_no_event() {
    let (_scratch, top) = repository();
    let (mut watch, _received) = watch_of_one_checkout(&top, true).await;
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
    let (mut watch, _received) = watch_with_no_order();
    let order = |is_frontmost| order_of(&top, vec![worktree(&top, "main", true)], is_frontmost);
    apply(&mut watch, order(false)).await;
    linked_worktree(&top, "feature");
    relists(&mut watch);

    apply(&mut watch, order(true)).await;

    assert_eq!(relists(&mut watch), 1);
}

#[tokio::test]
async fn a_worktree_added_between_a_projects_look_and_its_arming_asks_for_a_list() {
    let (_scratch, top) = repository();
    let (mut watch, _received) = watch_with_no_order();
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
