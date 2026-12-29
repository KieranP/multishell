use std::path::Path;

use multishell_core::model::settings::{DiffAlgorithm, GitStatusIndicator};

use super::*;
use crate::file_change::tests::counted;
use crate::test_repository::{
    commit_file, git_allowing_files, git_directory_files, git_failing_at, git_for_tests, git_in,
    repository, scripted_git, try_git, upstream_at, write_file,
};
use crate::{ChangeKind, FileLines, TextSearchQuery, UntrackedLineMemo, read_status, search_text};

fn order(since: ChangesSince) -> FileListingOrder {
    FileListingOrder {
        since,
        counting: StatusCounting::default(),
        lists_ignored: true,
    }
}

async fn listing(top: &Path, since: ChangesSince) -> FileListing {
    listing_with(&git_for_tests(), top, &order(since))
        .await
        .unwrap()
}

async fn listing_with(
    git: &Path,
    top: &Path,
    order: &FileListingOrder,
) -> Result<FileListing, GitRefusal> {
    list_files(git, top, order, &UntrackedLineMemo::default()).await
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
    commit_file(&top, ".gitignore", "target/\n*.log\n");
    commit_file(&top, "src/lib.rs", "pub fn a() {}\n");
    write_file(&top, "notes/todo.txt", "one\ntwo\n");
    write_file(&top, "target/debug/app", "binary");
    write_file(&top, "run.log", "log");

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
async fn the_index_new_files_ignored_entries_and_changes_are_read_side_by_side() {
    let (scratch, top) = repository();
    commit_file(&top, "a.txt", "a\n");
    write_file(&top, "a.txt", "b\n");
    write_file(&top, "new.txt", "new\n");
    let begun = scratch.path().join("begun");
    std::fs::create_dir(&begun).unwrap();
    let body = format!(
        "case \"$*\" in
*'ls-files -t'*) read=index ;;
*--ignored*) read=ignored ;;
*--others*) read=new ;;
*diff-index*) read=changes ;;
*) exec \"$GIT\" \"$@\" ;;
esac
touch '{begun}'/$read
looks=0
while [ $(ls '{begun}' | wc -l) -lt 4 ]; do
  looks=$((looks + 1))
  [ $looks -gt 200 ] && exit 1
  sleep 0.05
done
exec \"$GIT\" \"$@\"",
        begun = begun.display()
    );
    let git = scripted_git(scratch.path(), &body);

    let listing = listing_with(&git, &top, &order(ChangesSince::Head))
        .await
        .unwrap();

    assert_eq!(
        changes_by_path(&listing),
        [
            ("a.txt", ChangeKind::Modified, counted(1, 1)),
            ("new.txt", ChangeKind::Added, counted(1, 0)),
        ]
    );
}

#[tokio::test]
async fn files_a_sparse_checkout_leaves_off_disk_are_listed_and_named_as_such() {
    let (_scratch, top) = repository();
    commit_file(&top, "far/a.txt", "a\n");
    commit_file(&top, "near/b.txt", "b\n");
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
    commit_file(&top, ".gitignore", "target/\n");
    write_file(&top, "target/app", "binary");
    let order = FileListingOrder {
        lists_ignored: false,
        ..order(ChangesSince::Head)
    };

    let listing = listing_with(&git_for_tests(), &top, &order).await.unwrap();

    assert!(listing.ignored.is_empty());
}

#[tokio::test]
async fn each_change_since_head_says_how_its_path_changed_with_its_lines() {
    let (_scratch, top) = repository();
    commit_file(&top, "README.md", "one\ntwo\n");
    commit_file(&top, "docs/format.md", "a\nb\nc\nd\ne\nf\n");
    write_file(&top, "README.md", "one\nthree\n");
    std::fs::remove_file(top.join("docs/format.md")).unwrap();
    write_file(&top, "notes/todo.txt", "x\ny\n");
    write_file(&top, "src/staged.rs", "fn a() {}\n");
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

fn date_to_the_epoch(path: &Path) {
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_modified(std::time::SystemTime::UNIX_EPOCH)
        .unwrap();
}

#[tokio::test]
async fn a_file_whose_stat_alone_moved_is_no_change() {
    let (_scratch, top) = repository();
    commit_file(&top, "README.md", "one\n");
    date_to_the_epoch(&top.join("README.md"));

    for since in [
        ChangesSince::BranchedFrom("refs/heads/main".to_owned()),
        ChangesSince::Head,
    ] {
        let listing = listing(&top, since).await;

        assert!(listing.changes.is_empty(), "{listing:?}");
    }
}

#[tokio::test]
async fn a_file_taken_out_of_the_index_and_left_on_disk_is_listed_deleted_and_added() {
    let (_scratch, top) = repository();
    commit_file(&top, "kept.txt", "a\nb\n");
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
async fn staged_only_lists_the_index_alone_and_still_names_the_new_files() {
    let (_scratch, top) = repository();
    commit_file(&top, "a.txt", "one\n");
    write_file(&top, "a.txt", "two\n");
    write_file(&top, "b.txt", "new\n");
    git_in(&top, &["add", "b.txt"]);
    write_file(&top, "c.txt", "untracked\n");
    let order = FileListingOrder {
        counting: StatusCounting {
            indicator: GitStatusIndicator::StagedOnly,
            algorithm: DiffAlgorithm::Histogram,
        },
        ..order(ChangesSince::Head)
    };

    let listing = listing_with(&git_for_tests(), &top, &order).await.unwrap();

    assert_eq!(
        changes_by_path(&listing),
        [("b.txt", ChangeKind::Added, counted(1, 0))]
    );
    assert_eq!(listing.untracked, ["c.txt"]);
}

#[tokio::test]
async fn a_new_file_the_status_read_counted_is_not_read_again() {
    let (_scratch, top) = repository();
    write_file(&top, "new.txt", "a\nb\n");
    let (git, memo) = (git_for_tests(), UntrackedLineMemo::default());
    let counting = StatusCounting::default();
    read_status(&git, &top, counting, None, &memo)
        .await
        .unwrap();
    let path = top.join("new.txt");
    let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
    write_file(&top, "new.txt", "abcd");
    let rewritten = std::fs::File::options().write(true).open(&path).unwrap();
    rewritten.set_modified(modified).unwrap();

    let listing = list_files(&git, &top, &order(ChangesSince::Head), &memo)
        .await
        .unwrap();

    assert_eq!(
        changes_by_path(&listing),
        [("new.txt", ChangeKind::Added, counted(2, 0))]
    );
}

async fn listed_as_the_badge_counts(top: &Path) -> FileListing {
    let memo = UntrackedLineMemo::default();
    let counting = StatusCounting::default();
    let badge = read_status(&git_for_tests(), top, counting, None, &memo)
        .await
        .unwrap();
    let listing = listing(top, ChangesSince::Head).await;
    assert_eq!(listing.changes.len(), badge.changed_files, "{listing:?}");
    listing
}

#[tokio::test]
async fn a_change_only_the_index_holds_is_listed_as_the_badge_counts_it() {
    let (_scratch, top) = repository();
    commit_file(&top, "put-back.txt", "one\n");
    write_file(&top, "put-back.txt", "two\n");
    write_file(&top, "dropped.txt", "new\n");
    git_in(&top, &["add", "."]);
    write_file(&top, "put-back.txt", "one\n");
    std::fs::remove_file(top.join("dropped.txt")).unwrap();

    let listing = listed_as_the_badge_counts(&top).await;

    assert_eq!(
        changes_by_path(&listing),
        [
            ("dropped.txt", ChangeKind::Deleted, FileLines::NotCounted),
            ("put-back.txt", ChangeKind::Modified, FileLines::NotCounted),
        ]
    );
}

#[tokio::test]
async fn a_submodule_holding_only_a_new_file_is_listed_as_the_badge_counts_it() {
    let (scratch, top) = repository();
    let upstream = scratch.path().join("upstream");
    upstream_at(&upstream);
    let url = upstream.to_str().unwrap();
    git_allowing_files(&top, &["submodule", "add", "-q", url, "sub"]);
    git_in(&top, &["commit", "-q", "-m", "add sub"]);
    write_file(&top, "sub/new.txt", "new\n");

    let listing = listed_as_the_badge_counts(&top).await;

    assert_eq!(
        changes_by_path(&listing),
        [("sub", ChangeKind::Modified, FileLines::NotCounted)]
    );
}

#[tokio::test]
async fn staged_only_leaves_out_a_file_the_index_only_intends_to_add() {
    let (_scratch, top) = repository();
    write_file(&top, "intended.txt", "one\n");
    git_in(&top, &["add", "-N", "intended.txt"]);
    let order = FileListingOrder {
        counting: StatusCounting {
            indicator: GitStatusIndicator::StagedOnly,
            ..StatusCounting::default()
        },
        ..order(ChangesSince::Head)
    };

    let listing = listing_with(&git_for_tests(), &top, &order).await.unwrap();

    assert!(listing.changes.is_empty(), "{:?}", listing.changes);
}

#[tokio::test]
async fn a_binary_file_whose_date_alone_moved_is_no_change() {
    let (_scratch, top) = repository();
    commit_file(&top, "icon.png", "a\0b\n");
    date_to_the_epoch(&top.join("icon.png"));

    let listing = listed_as_the_badge_counts(&top).await;

    assert!(listing.changes.is_empty(), "{:?}", listing.changes);
}

#[tokio::test]
async fn a_conflicted_path_the_incoming_side_deleted_is_listed_as_deleted_and_one_both_added_as_modified()
 {
    let (_scratch, top) = repository();
    commit_file(&top, "theirs-deleted.txt", "a\n");
    git_in(&top, &["checkout", "-q", "-b", "other"]);
    git_in(&top, &["rm", "-q", "theirs-deleted.txt"]);
    commit_file(&top, "both-added.txt", "theirs\n");
    git_in(&top, &["checkout", "-q", "main"]);
    commit_file(&top, "theirs-deleted.txt", "b\n");
    commit_file(&top, "both-added.txt", "ours\n");
    try_git(&top, &["merge", "-q", "other"]);

    let listing = listed_as_the_badge_counts(&top).await;

    assert_eq!(
        changes_by_path(&listing),
        [
            (
                "both-added.txt",
                ChangeKind::Modified,
                FileLines::NotCounted
            ),
            (
                "theirs-deleted.txt",
                ChangeKind::Deleted,
                FileLines::NotCounted
            ),
        ]
    );
}

#[tokio::test]
async fn before_the_first_commit_every_staged_file_is_added() {
    let scratch = multishell_test_support::scratch::scratch_dir("git");
    let top = scratch.path().join("fresh");
    std::fs::create_dir(&top).unwrap();
    git_in(&top, &["init", "-q"]);
    write_file(&top, "a.txt", "one\ntwo\n");
    git_in(&top, &["add", "a.txt"]);

    let listing = listing(&top, ChangesSince::Head).await;

    assert_eq!(
        changes_by_path(&listing),
        [("a.txt", ChangeKind::Added, counted(2, 0))]
    );
}

#[tokio::test]
async fn a_head_git_cannot_read_lists_the_changes_and_not_every_tracked_file_as_new() {
    let (scratch, top) = repository();
    commit_file(&top, "kept.txt", "a\n");
    commit_file(&top, "edited.txt", "a\n");
    write_file(&top, "edited.txt", "b\n");
    let git = git_failing_at(scratch.path(), "*rev-parse*");

    let listing = listing_with(&git, &top, &order(ChangesSince::Head))
        .await
        .unwrap();

    assert_eq!(
        changes_by_path(&listing),
        [("edited.txt", ChangeKind::Modified, counted(1, 1))]
    );
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_new_file_whose_name_is_not_utf8_is_listed_with_its_lines() {
    use std::os::unix::ffi::OsStrExt;
    let (_scratch, top) = repository();
    let odd = top.join(std::ffi::OsStr::from_bytes(b"caf\xe9.txt"));
    std::fs::write(odd, "one\ntwo\nthree\n").unwrap();

    let listing = listing(&top, ChangesSince::Head).await;

    assert_eq!(
        changes_by_path(&listing),
        [("caf\u{fffd}.txt", ChangeKind::Added, counted(3, 0))]
    );
}

#[tokio::test]
async fn branch_counts_from_where_the_branch_left_its_base_committed_or_not() {
    let (_scratch, top) = repository();
    commit_file(&top, "README.md", "one\n");
    commit_file(&top, "gone.txt", "a\nb\n");
    let merge_base = git_in(&top, &["rev-parse", "HEAD"]);
    git_in(&top, &["branch", "feature"]);
    commit_file(&top, "later-on-main.txt", "main\n");
    git_in(&top, &["checkout", "-q", "feature"]);
    commit_file(&top, "src/search.rs", "fn find() {}\n");
    git_in(&top, &["rm", "-q", "gone.txt"]);
    git_in(&top, &["commit", "-q", "-m", "drop"]);
    write_file(&top, "README.md", "one\ntwo\n");

    let listing = listing(
        &top,
        ChangesSince::BranchedFrom("refs/heads/main".to_owned()),
    )
    .await;

    assert_eq!(
        changes_by_path(&listing),
        [
            ("README.md", ChangeKind::Modified, counted(1, 0)),
            ("gone.txt", ChangeKind::Deleted, counted(0, 2)),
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
    commit_file(&top, "README.md", "one\n");
    git_in(&top, &["checkout", "-q", "--orphan", "other"]);
    git_in(&top, &["commit", "-q", "-m", "elsewhere"]);
    write_file(&top, "README.md", "two\n");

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
    commit_file(&top, "feature.txt", "one\n");
    git_in(&top, &["checkout", "-q", "main"]);
    commit_file(&top, "main.txt", "one\n");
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

    let read = listing_with(&git_for_tests(), &clone, &order(since.clone())).await;

    assert!(read.is_err(), "{:?}", read.map(|it| it.comparison));
    git_in(&clone, &["fetch", "-q", "--unshallow"]);
    let whole = listing(&clone, since).await;
    assert_eq!(
        changes_by_path(&whole),
        [("feature.txt", ChangeKind::Added, counted(1, 0))]
    );
}

#[tokio::test]
async fn a_base_git_cannot_read_fails_the_listing() {
    let (_scratch, top) = repository();

    let failed = listing_with(
        &git_for_tests(),
        &top,
        &order(ChangesSince::BranchedFrom("refs/heads/gone".to_owned())),
    )
    .await;

    assert!(failed.is_err());
}

fn lose_committed_contents(top: &Path, revision: &str, file: &str) {
    let blob = git_in(top, &["rev-parse", &format!("{revision}:{file}")]);
    let (folder, name) = blob.split_at(2);
    std::fs::remove_file(top.join(".git/objects").join(folder).join(name)).unwrap();
}

#[tokio::test]
async fn a_branch_diff_git_cannot_read_fails_the_listing_and_is_not_an_unchanged_branch() {
    let (_scratch, top) = repository();
    commit_file(&top, "README.md", "one\n");
    git_in(&top, &["checkout", "-q", "-b", "feature"]);
    commit_file(&top, "README.md", "one\ntwo\n");
    lose_committed_contents(&top, "main", "README.md");
    let since = ChangesSince::BranchedFrom("refs/heads/main".to_owned());

    let read = listing_with(&git_for_tests(), &top, &order(since)).await;

    assert!(read.is_err(), "{:?}", read.map(|it| it.changes));
}

#[tokio::test]
async fn a_diff_since_head_git_cannot_read_still_lists_what_status_names() {
    let (_scratch, top) = repository();
    commit_file(&top, "README.md", "one\n");
    commit_file(&top, "gone.txt", "a\n");
    write_file(&top, "README.md", "one\ntwo\n");
    std::fs::remove_file(top.join("gone.txt")).unwrap();
    write_file(&top, "staged.txt", "b\n");
    git_in(&top, &["add", "staged.txt"]);
    write_file(&top, "new.txt", "c\n");
    lose_committed_contents(&top, "HEAD", "README.md");

    let listing = listing(&top, ChangesSince::Head).await;

    assert_eq!(
        changes_by_path(&listing),
        [
            ("README.md", ChangeKind::Modified, FileLines::NotCounted),
            ("gone.txt", ChangeKind::Deleted, FileLines::NotCounted),
            ("new.txt", ChangeKind::Added, counted(1, 0)),
            ("staged.txt", ChangeKind::Added, counted(1, 0)),
        ]
    );
}

#[tokio::test]
async fn under_staged_only_a_diff_git_cannot_read_lists_what_status_names_as_staged() {
    let (_scratch, top) = repository();
    commit_file(&top, "README.md", "one\n");
    commit_file(&top, "edited.txt", "a\n");
    write_file(&top, "README.md", "one\ntwo\n");
    git_in(&top, &["add", "README.md"]);
    write_file(&top, "edited.txt", "b\n");
    lose_committed_contents(&top, "HEAD", "README.md");
    let order = FileListingOrder {
        counting: StatusCounting {
            indicator: GitStatusIndicator::StagedOnly,
            ..StatusCounting::default()
        },
        ..order(ChangesSince::Head)
    };

    let listing = listing_with(&git_for_tests(), &top, &order).await.unwrap();

    assert_eq!(
        changes_by_path(&listing),
        [("README.md", ChangeKind::Modified, FileLines::NotCounted)]
    );
}

#[tokio::test]
async fn a_submodule_is_marked_among_the_tracked_paths() {
    let (scratch, top) = repository();
    let upstream = scratch.path().join("upstream");
    upstream_at(&upstream);
    git_allowing_files(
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
fn an_ignored_folders_entries_say_which_are_folders_and_a_link_out_is_a_file() {
    let scratch = multishell_test_support::scratch::scratch_dir("folder");
    let top = scratch.path().join("top");
    write_file(&top, "node_modules/pkg/index.js", "x");
    write_file(&top, "node_modules/.bin", "y");
    let outside = scratch.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(
        top.join("node_modules/pkg"),
        top.join("node_modules/inside"),
    )
    .unwrap();
    std::os::unix::fs::symlink(&outside, top.join("node_modules/out")).unwrap();

    let FolderContents {
        mut entries,
        linked_path,
    } = folder_contents(&top, "node_modules");
    assert_eq!(linked_path, None);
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
    let out = folder_contents(&top, "node_modules/out");
    assert_eq!(out, FolderContents::default());
    let inside = folder_contents(&top, "node_modules/inside");
    assert_eq!(inside.linked_path.as_deref(), Some("node_modules/pkg"));
    assert_eq!(inside.entries.len(), 1);
}

#[tokio::test]
async fn listing_and_searching_files_write_nothing_under_dot_git() {
    let (_scratch, top) = repository();
    for name in ["a.txt", "touched.txt"] {
        std::fs::write(top.join(name), "one\n").unwrap();
    }
    git_in(&top, &["add", "."]);
    git_in(&top, &["commit", "-q", "-m", "files"]);
    std::fs::write(top.join("a.txt"), "two\n").unwrap();
    std::fs::write(top.join("touched.txt"), "one\n").unwrap();
    let before = git_directory_files(&top);
    let git = git_for_tests();

    for since in [
        ChangesSince::Head,
        ChangesSince::BranchedFrom("refs/heads/main".to_owned()),
    ] {
        let listing = FileListingOrder {
            since: since.clone(),
            counting: StatusCounting::default(),
            lists_ignored: true,
        };
        assert_eq!(
            listing_with(&git, &top, &listing)
                .await
                .unwrap()
                .tracked
                .len(),
            2
        );
    }
    let query = TextSearchQuery {
        text: "two".to_owned(),
        ..TextSearchQuery::default()
    };
    let (_keep, mut stop) = tokio::sync::oneshot::channel();
    search_text(&git, &top, &query, &mut stop, |_| {})
        .await
        .unwrap();

    assert_eq!(git_directory_files(&top), before);
}
