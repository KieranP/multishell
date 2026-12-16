use std::path::Path;

use multishell_core::model::settings::{DiffAlgorithm, GitStatusIndicator};

use super::*;
use crate::git::FileLines;
use crate::git::test_repository::{git_for_tests, git_in, repository, upstream_at};

fn write(top: &Path, file: &str, content: &str) {
    let path = top.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn commit(top: &Path, file: &str, content: &str) {
    write(top, file, content);
    git_in(top, &["add", file]);
    git_in(top, &["commit", "-q", "-m", file]);
}

fn order(since: ChangesSince) -> FileListingOrder {
    FileListingOrder {
        since,
        counting: StatusCounting::default(),
        lists_ignored: true,
    }
}

async fn listing(top: &Path, since: ChangesSince) -> FileListing {
    list_files(&git_for_tests(), top, &order(since))
        .await
        .unwrap()
}

fn counted(insertions: usize, deletions: usize) -> FileLines {
    FileLines::Counted {
        insertions,
        deletions,
    }
}

fn changes_by_path(listing: &FileListing) -> Vec<(&str, ChangeKind, FileLines)> {
    let mut changes: Vec<_> = listing
        .changes
        .iter()
        .map(|change| (change.path.as_str(), change.kind, change.lines))
        .collect();
    changes.sort_by(|a, b| {
        a.0.cmp(b.0)
            .then(format!("{:?}", a.1).cmp(&format!("{:?}", b.1)))
    });
    changes
}

#[tokio::test]
async fn the_index_new_files_and_what_git_ignores_are_listed_an_ignored_folder_as_one_entry() {
    let (_scratch, top) = repository();
    commit(&top, ".gitignore", "target/\n*.log\n");
    commit(&top, "src/lib.rs", "pub fn a() {}\n");
    write(&top, "notes/todo.txt", "one\ntwo\n");
    write(&top, "target/debug/app", "binary");
    write(&top, "run.log", "log");

    let listing = listing(&top, ChangesSince::Head).await;

    assert_eq!(listing.tracked, [".gitignore", "src/lib.rs"]);
    assert_eq!(listing.untracked, ["notes/todo.txt"]);
    assert_eq!(listing.untracked_count, 1);
    let mut ignored = listing.ignored.clone();
    ignored.sort();
    assert_eq!(ignored, ["run.log", "target/"]);
    assert!(!listing.is_tracked_capped);
}

#[tokio::test]
async fn files_a_sparse_checkout_leaves_off_disk_are_listed_and_named_as_such() {
    let (_scratch, top) = repository();
    commit(&top, "far/a.txt", "a\n");
    commit(&top, "near/b.txt", "b\n");
    git_in(&top, &["sparse-checkout", "set", "near"]);
    assert!(!top.join("far/a.txt").exists());

    let listing = listing(&top, ChangesSince::Head).await;

    assert_eq!(listing.tracked, ["far/a.txt", "near/b.txt"]);
    assert_eq!(listing.not_checked_out, ["far/a.txt"]);
    assert!(listing.changes.is_empty());
}

#[tokio::test]
async fn ignored_entries_are_not_read_with_hidden_files_off() {
    let (_scratch, top) = repository();
    commit(&top, ".gitignore", "target/\n");
    write(&top, "target/app", "binary");
    let order = FileListingOrder {
        lists_ignored: false,
        ..order(ChangesSince::Head)
    };

    let listing = list_files(&git_for_tests(), &top, &order).await.unwrap();

    assert!(listing.ignored.is_empty());
}

#[tokio::test]
async fn each_change_since_head_says_how_its_path_changed_with_its_lines() {
    let (_scratch, top) = repository();
    commit(&top, "README.md", "one\ntwo\n");
    commit(&top, "docs/format.md", "a\nb\nc\nd\ne\nf\n");
    write(&top, "README.md", "one\nthree\n");
    std::fs::remove_file(top.join("docs/format.md")).unwrap();
    write(&top, "notes/todo.txt", "x\ny\n");
    write(&top, "src/staged.rs", "fn a() {}\n");
    git_in(&top, &["add", "src/staged.rs"]);

    let listing = listing(&top, ChangesSince::Head).await;

    assert_eq!(
        changes_by_path(&listing),
        [
            ("README.md", ChangeKind::Modified, counted(1, 1)),
            ("docs/format.md", ChangeKind::Deleted, counted(0, 6)),
            ("notes/todo.txt", ChangeKind::Added, counted(2, 0)),
            ("src/staged.rs", ChangeKind::Added, counted(1, 0)),
        ]
    );
    assert_eq!(listing.comparison, Some(ListedComparison::Head));
}

#[tokio::test]
async fn a_file_whose_stat_alone_moved_is_no_change() {
    let (_scratch, top) = repository();
    commit(&top, "README.md", "one\n");
    write(&top, "README.md", "one\n");

    let listing = listing(&top, ChangesSince::Head).await;

    assert!(listing.changes.is_empty(), "{:?}", listing.changes);
}

#[tokio::test]
async fn a_file_taken_out_of_the_index_and_left_on_disk_is_listed_deleted_and_added() {
    let (_scratch, top) = repository();
    commit(&top, "kept.txt", "a\nb\n");
    git_in(&top, &["rm", "-q", "--cached", "kept.txt"]);

    let listing = listing(&top, ChangesSince::Head).await;

    assert_eq!(
        changes_by_path(&listing),
        [
            ("kept.txt", ChangeKind::Added, counted(2, 0)),
            ("kept.txt", ChangeKind::Deleted, counted(0, 2)),
        ]
    );
}

#[tokio::test]
async fn staged_only_counts_the_index_and_no_new_files_lines() {
    let (_scratch, top) = repository();
    commit(&top, "a.txt", "one\n");
    write(&top, "a.txt", "two\n");
    write(&top, "b.txt", "new\n");
    git_in(&top, &["add", "b.txt"]);
    write(&top, "c.txt", "untracked\n");
    let order = FileListingOrder {
        counting: StatusCounting {
            indicator: GitStatusIndicator::StagedOnly,
            algorithm: DiffAlgorithm::Histogram,
        },
        ..order(ChangesSince::Head)
    };

    let listing = list_files(&git_for_tests(), &top, &order).await.unwrap();

    assert_eq!(
        changes_by_path(&listing),
        [
            ("b.txt", ChangeKind::Added, counted(1, 0)),
            ("c.txt", ChangeKind::Added, FileLines::NotCounted),
        ]
    );
}

#[tokio::test]
async fn before_the_first_commit_every_staged_file_is_added() {
    let scratch = multishell_test_support::scratch::scratch_dir("git");
    let top = scratch.path().join("fresh");
    std::fs::create_dir(&top).unwrap();
    git_in(&top, &["init", "-q"]);
    write(&top, "a.txt", "one\ntwo\n");
    git_in(&top, &["add", "a.txt"]);

    let listing = listing(&top, ChangesSince::Head).await;

    assert_eq!(
        changes_by_path(&listing),
        [("a.txt", ChangeKind::Added, counted(2, 0))]
    );
}

#[tokio::test]
async fn branch_counts_from_where_the_branch_left_its_base_committed_or_not() {
    let (_scratch, top) = repository();
    commit(&top, "README.md", "one\n");
    git_in(&top, &["checkout", "-q", "-b", "feature"]);
    commit(&top, "src/search.rs", "fn find() {}\n");
    write(&top, "README.md", "one\ntwo\n");
    let merge_base = git_in(&top, &["merge-base", "HEAD", "refs/heads/main"]);

    let listing = listing(
        &top,
        ChangesSince::BranchedFrom("refs/heads/main".to_owned()),
    )
    .await;

    assert_eq!(
        changes_by_path(&listing),
        [
            ("README.md", ChangeKind::Modified, counted(1, 0)),
            ("src/search.rs", ChangeKind::Added, counted(1, 0)),
        ]
    );
    assert_eq!(
        listing.comparison,
        Some(ListedComparison::Branch {
            merge_base: Some(merge_base)
        })
    );
}

#[tokio::test]
async fn a_branch_sharing_no_history_with_its_base_counts_from_head_and_says_so() {
    let (_scratch, top) = repository();
    commit(&top, "README.md", "one\n");
    git_in(&top, &["checkout", "-q", "--orphan", "other"]);
    git_in(&top, &["commit", "-q", "-m", "elsewhere"]);
    write(&top, "README.md", "two\n");

    let listing = listing(
        &top,
        ChangesSince::BranchedFrom("refs/heads/main".to_owned()),
    )
    .await;

    assert_eq!(
        listing.comparison,
        Some(ListedComparison::Branch { merge_base: None })
    );
    assert_eq!(
        changes_by_path(&listing),
        [("README.md", ChangeKind::Modified, counted(1, 1))]
    );
}

#[tokio::test]
async fn a_merge_base_past_a_shallow_clones_cut_fails_the_listing_and_is_no_verdict() {
    let (scratch, top) = repository();
    git_in(&top, &["checkout", "-q", "-b", "feature"]);
    commit(&top, "feature.txt", "one\n");
    git_in(&top, &["checkout", "-q", "main"]);
    commit(&top, "main.txt", "one\n");
    let clone = scratch.path().join("shallow");
    let origin = format!("file://{}", top.display());
    let cut = ["clone", "-q", "--depth", "1", "--no-single-branch"];
    let cut = [
        &cut[..],
        &["-b", "feature", &origin, clone.to_str().unwrap()],
    ]
    .concat();
    git_in(&top, &cut);
    let since = ChangesSince::BranchedFrom("refs/remotes/origin/main".to_owned());

    let read = list_files(&git_for_tests(), &clone, &order(since.clone())).await;

    assert!(read.is_err(), "{:?}", read.map(|it| it.comparison));
    git_in(&clone, &["fetch", "-q", "--unshallow"]);
    let whole = listing(&clone, since).await;
    assert_eq!(
        changes_by_path(&whole),
        [("feature.txt", ChangeKind::Added, counted(1, 0))]
    );
}

#[tokio::test]
async fn a_base_git_cannot_read_fails_the_listing_so_the_last_is_kept() {
    let (_scratch, top) = repository();

    let failed = list_files(
        &git_for_tests(),
        &top,
        &order(ChangesSince::BranchedFrom("refs/heads/gone".to_owned())),
    )
    .await;

    assert!(failed.is_err());
}

#[tokio::test]
async fn a_submodule_is_marked_among_the_tracked_paths() {
    let (scratch, top) = repository();
    let upstream = scratch.path().join("upstream");
    upstream_at(&upstream);
    crate::git::test_repository::git_allowing_files(
        &top,
        &[
            "submodule",
            "add",
            "-q",
            upstream.to_str().unwrap(),
            "vendor/lib",
        ],
    );

    let listing = listing(&top, ChangesSince::Head).await;

    assert_eq!(listing.submodules, ["vendor/lib"]);
    assert!(listing.tracked.contains(&"vendor/lib".to_owned()));
}

#[test]
fn a_raw_record_says_how_and_numstat_says_which_paths_changed() {
    let output = b":100644 100644 aaa 000 M\0touched.txt\0:100644 100644 aaa 000 M\0edited.txt\0\
:000000 100644 000 bbb A\0new.bin\0:100644 100644 aaa bbb U\0both.txt\0\
2\t1\tedited.txt\0-\t-\tnew.bin\x000\t0\tboth.txt\0";

    let changes = changes::parse_raw_numstat(output);

    let listed: Vec<(&str, ChangeKind, FileLines)> = changes
        .iter()
        .map(|it| (it.path.as_str(), it.kind, it.lines))
        .collect();
    assert_eq!(
        listed,
        [
            ("edited.txt", ChangeKind::Modified, counted(2, 1)),
            ("new.bin", ChangeKind::Added, FileLines::Unscored),
            ("both.txt", ChangeKind::Modified, FileLines::NotCounted),
        ]
    );
}

#[test]
fn a_path_both_removed_from_the_index_and_left_on_disk_reads_as_added() {
    assert_eq!(
        ChangeKind::Deleted.combined(ChangeKind::Added),
        ChangeKind::Added
    );
    assert_eq!(
        ChangeKind::Added.combined(ChangeKind::Deleted),
        ChangeKind::Added
    );
    assert_eq!(
        ChangeKind::Modified.combined(ChangeKind::Deleted),
        ChangeKind::Deleted
    );
}

#[test]
fn an_ignored_folders_entries_say_which_are_folders_and_a_link_out_is_a_file() {
    let scratch = multishell_test_support::scratch::scratch_dir("folder");
    let top = scratch.path().join("top");
    write(&top, "node_modules/pkg/index.js", "x");
    write(&top, "node_modules/.bin", "y");
    let outside = scratch.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(
        top.join("node_modules/pkg"),
        top.join("node_modules/inside"),
    )
    .unwrap();
    std::os::unix::fs::symlink(&outside, top.join("node_modules/out")).unwrap();

    let mut entries = folder_entries(&top, "node_modules");
    entries.sort_by(|a, b| a.name.cmp(&b.name));

    let listed: Vec<(&str, bool)> = entries
        .iter()
        .map(|it| (it.name.as_str(), it.is_folder))
        .collect();
    assert_eq!(
        listed,
        [
            (".bin", false),
            ("inside", true),
            ("out", false),
            ("pkg", true)
        ]
    );
    assert!(folder_entries(&top, "node_modules/out").is_empty());
}
