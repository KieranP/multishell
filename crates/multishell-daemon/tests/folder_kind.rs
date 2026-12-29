//! A folder's kind asked across the wire the app uses.
#![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::unwrap_used,
    reason = "a panic is how a test fails"
)]

use multishell_daemon::{DaemonSetup, connect_in_process};
use multishell_git::FolderKind;
use multishell_test_support::scratch::scratch_dir;

#[tokio::test]
async fn a_folder_asked_about_over_the_connection_is_answered_by_the_hosts_git() {
    let scratch = scratch_dir("folder-kind");
    let client = connect_in_process(DaemonSetup::default()).await.unwrap();

    let plain = client.folder_kind(scratch.path().to_owned()).await.unwrap();
    let gone = client
        .folder_kind(scratch.path().join("gone"))
        .await
        .unwrap();

    assert_eq!(
        (plain, gone),
        (FolderKind::NotARepository, FolderKind::Missing)
    );
}

#[tokio::test]
async fn a_host_says_whether_a_folder_is_there() {
    let scratch = scratch_dir("folder-kind");
    let client = connect_in_process(DaemonSetup::default()).await.unwrap();

    let there = client.has_folder(scratch.path().to_owned()).await.unwrap();
    let gone = client
        .has_folder(scratch.path().join("gone"))
        .await
        .unwrap();

    assert_eq!((there, gone), (true, false));
}
