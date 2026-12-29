use multishell_git::test_repository::commit_file;

use super::*;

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
    watch.sees_within(Duration::from_secs(2), |_| false).await;

    std::fs::write(top.join("a.txt"), "z\n").unwrap();

    watch
        .until(|event| match event {
            GitStateEvent::FilesChanged {
                worktree,
                paths: Some(paths),
            } if worktree == top => paths.iter().any(|path| path == "a.txt").then_some(()),
            _ => None,
        })
        .await;
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn a_change_in_a_folder_stored_decomposed_names_it_as_the_disk_and_as_git_spell_it() {
    let (_scratch, top) = repository();
    let decomposed = "cafe\u{301}";
    std::fs::create_dir(top.join(decomposed)).unwrap();
    commit_file(&top, "caf\u{e9}/a.txt", "x\n");
    let mut watch = watching(order_of(&top, vec![worktree(&top, "main", true)], true)).await;
    watch.status_where(&top, |_| true).await;

    std::fs::write(top.join(decomposed).join("a.txt"), "z\n").unwrap();

    let told = watch
        .until(|event| match event {
            GitStateEvent::FilesChanged {
                paths: Some(paths), ..
            } if paths.iter().any(|path| path.starts_with("caf")) => Some(paths),
            _ => None,
        })
        .await;
    for spelling in [decomposed, "caf\u{e9}"] {
        assert!(
            told.iter().any(|path| path.starts_with(spelling)),
            "{told:?}"
        );
    }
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
