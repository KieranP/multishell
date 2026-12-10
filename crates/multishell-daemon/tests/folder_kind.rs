//! A folder's kind asked across the wire the app uses.

use multishell_daemon::{DaemonSetup, FolderKind, connect_in_process};

#[tokio::test]
async fn a_folder_asked_about_over_the_connection_is_answered_by_the_hosts_git() {
    let scratch = tempfile::tempdir().unwrap();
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
