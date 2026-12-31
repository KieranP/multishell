use multishell_git::test_repository::{commit_file, try_git};
use multishell_git::{UpdateMethod, record_directory_from_git_file};

use super::*;
use crate::worktrees::{UpdateAbort, UpdateAbortOutcome};

fn worktree_clashing_with_main(top: &Path) -> PathBuf {
    let tree = linked_worktree(top, "work");
    for (folder, text) in [(top, "from main\n"), (&tree, "from work\n")] {
        commit_file(folder, "clash.txt", text);
    }
    tree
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
