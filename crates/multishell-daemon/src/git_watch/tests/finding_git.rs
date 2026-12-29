use multishell_test_support::rerun::{is_rerun, rerun_holding};
use multishell_test_support::scratch::scratch_dir;

use super::*;

const LATE_GIT: &str = "MULTISHELL_TEST_LATE_GIT";

#[tokio::test]
async fn with_no_git_on_the_path_a_due_scan_does_not_wake_the_watch_again_at_once() {
    let (_scratch, top) = repository();
    let (mut watch, _received) = watch_with_no_order();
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
    let test = "git_watch::tests::finding_git::git_installed_after_the_watch_began_is_found_as_the_login_shell_is_asked_again";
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
