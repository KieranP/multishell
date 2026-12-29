use multishell_git::MergeEvidence;

use super::super::merge_read_log::MergeReadKey;
use super::super::merge_states::verdict_basis_by_branch;
use super::*;

#[tokio::test]
async fn a_branch_merged_into_the_trunk_is_reported_merged() {
    let (_scratch, top) = repository();
    let tree = merged_worktree(&top);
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

/// Leaves the reads of `a`'s verdict under way; what they were asked with.
async fn scan_branch_a(watch: &mut GitWatch, top: &Path) -> MergeBasis {
    let worktrees = vec![
        worktree(top, "main", true),
        worktree(&top.join("a"), "a", false),
    ];
    apply(watch, order_of(top, worktrees, true)).await;
    let (scan, published) = scan_with_branches(&["a"]);
    let basis = verdict_basis_by_branch(&watch.projects[top].order, &scan)["a"].clone();
    watch.finish_scan(top, Some((scan, published)));
    basis
}

#[tokio::test]
async fn a_branch_whose_ref_is_gone_loses_its_verdict_and_is_asked_about_no_more() {
    let (_scratch, top) = repository();
    let (mut watch, _received) = watch_with_no_order();
    let basis = scan_branch_a(&mut watch, &top).await;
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
async fn a_verdict_read_while_the_trunk_moved_is_dropped_and_one_nothing_moved_under_is_kept() {
    for (moved_tip, expected) in [("base-tip", Some(merged_into_main())), ("newer-tip", None)] {
        let (_scratch, top) = repository();
        let (mut watch, _received) = watch_with_no_order();
        let basis = scan_branch_a(&mut watch, &top).await;
        assert!(watch.projects[&top].is_reading_merges);

        let (mut moved, published) = scan_with_branches(&["a"]);
        if let Some(trunk) = &mut moved.default_branch {
            moved_tip.clone_into(&mut trunk.tip);
        }
        watch.finish_scan(&top, Some((moved, published)));
        let landed = HashMap::from([("a".to_owned(), (merged_into_main(), basis))]);
        watch.finish_merges(&top, landed, HashMap::new());

        let kept = watch.projects[&top].merges.get("a");
        assert_eq!(kept.map(|it| it.state.clone()), expected, "{moved_tip}");
    }
}

/// Two projects whose branches were each read before at a known cost, the
/// round their first order began already over.
async fn two_projects_read_before(
    first: &Path,
    second: &Path,
    budget: Duration,
) -> (GitWatch, mpsc::Receiver<Frame>) {
    let (mut watch, received) = watch_with_no_order();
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
