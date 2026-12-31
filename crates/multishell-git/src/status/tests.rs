use std::os::unix::fs::MetadataExt;
use std::path::Path;

use multishell_test_support::scratch::{scratch_dir, set_mode};

use super::*;
use crate::test_repository::{
    add_remote, base_of, commit_file, git_failing_at, git_for_tests, git_in, logged_calls,
    logging_git, repository, scripted_git, try_git, upstream_at, write_file,
};

/// Myers, git's default, reads this edit as +1 −6; histogram and patience as +8 −13.
const EDIT_BEFORE: &str =
    "c\nc\na\nc\n\nc\n\nx\nc\nc\na\na\nb\nc\ny\n}\n}\na\n{\n}\n{\n}\nx\n{\ny\nc\na\nx\n\ny\n";
const EDIT_AFTER: &str =
    "c\nc\na\nc\n\nx\nc\nc\na\na\nc\ny\n}\na\n{\n}\n{\n}\nb\nx\n{\ny\nc\nx\ny\n";

const STAGED_ONLY: StatusCounting = StatusCounting {
    indicator: GitStatusIndicator::StagedOnly,
    algorithm: DiffAlgorithm::Histogram,
};

fn both_indicators() -> [StatusCounting; 2] {
    [StatusCounting::default(), STAGED_ONLY]
}

async fn status_of(top: &Path, counting: StatusCounting) -> WorktreeStatus {
    status_with(&git_for_tests(), top, counting, None)
        .await
        .unwrap()
}

async fn status_with(
    git: &Path,
    top: &Path,
    counting: StatusCounting,
    base: Option<&DefaultBranch>,
) -> Result<WorktreeStatus, GitRefusal> {
    read_status(git, top, counting, base, &UntrackedLineMemo::default()).await
}

/// `feature`, checked out, clashing with `main` over README.md.
fn clashing_branches(top: &Path) {
    commit_file(top, "README.md", "first\n");
    git_in(top, &["checkout", "-q", "-b", "feature"]);
    commit_file(top, "README.md", "from feature\n");
    git_in(top, &["checkout", "-q", "main"]);
    commit_file(top, "README.md", "from main\n");
    git_in(top, &["checkout", "-q", "feature"]);
}

async fn unfinished_after(top: &Path, arguments: &[&str]) -> (Option<UpdateMethod>, usize) {
    try_git(top, arguments);
    let status = status_of(top, StatusCounting::default()).await;
    (status.unfinished_update, status.conflicted)
}

#[tokio::test]
async fn a_new_file_renamed_or_swapped_for_one_as_long_moves_the_status() {
    let (_scratch, top) = repository();
    write_file(&top, "notes.txt", "a\n");
    let before = status_of(&top, StatusCounting::default()).await;

    std::fs::rename(top.join("notes.txt"), top.join("ideas.txt")).unwrap();
    let renamed = status_of(&top, StatusCounting::default()).await;

    assert_eq!(renamed.untracked, before.untracked);
    assert_ne!(renamed.marks.listing, before.marks.listing);
}

#[tokio::test]
async fn lines_moving_from_one_changed_file_to_another_move_the_status() {
    for indicator in both_indicators() {
        let (_scratch, top) = repository();
        for (file, lines) in [("a.txt", "1\n2\n"), ("b.txt", "1\n")] {
            write_file(&top, file, lines);
            git_in(&top, &["add", file]);
        }
        let before = status_of(&top, indicator).await;

        for (file, lines) in [("a.txt", "1\n"), ("b.txt", "1\n2\n")] {
            write_file(&top, file, lines);
            git_in(&top, &["add", file]);
        }
        let after = status_of(&top, indicator).await;

        assert_eq!(after.insertions, before.insertions);
        assert_ne!(after.marks.listing, before.marks.listing);
    }
}

#[tokio::test]
async fn a_commit_dropped_where_nothing_counts_it_moves_the_status() {
    let (_scratch, top) = repository();
    commit_file(&top, "dropped.txt", "a\n");
    let before = status_of(&top, StatusCounting::default()).await;

    git_in(&top, &["reset", "-q", "--hard", "HEAD~1"]);
    let after = status_of(&top, StatusCounting::default()).await;

    assert!(before.is_clean_and_in_sync() && after.is_clean_and_in_sync());
    assert_ne!(after.marks.listing, before.marks.listing);
}

#[tokio::test]
async fn a_changed_file_written_again_with_as_many_lines_moves_only_the_contents() {
    for indicator in both_indicators() {
        let (_scratch, top) = repository();
        commit_file(&top, "a.txt", "one\n");
        write_file(&top, "a.txt", "two\n");
        let before = status_of(&top, indicator).await;

        write_file(&top, "a.txt", "three\n");
        let after = status_of(&top, indicator).await;

        assert_eq!(after.marks.listing, before.marks.listing);
        assert_ne!(after.marks.contents, before.marks.contents);
    }
}

#[tokio::test]
async fn a_new_file_past_those_whose_lines_are_counted_moves_the_contents_as_it_is_written() {
    let (_scratch, top) = repository();
    for index in 0..=untracked_lines::FILE_LIMIT {
        write_file(&top, &format!("{index:04}.txt"), "one\n");
    }
    let before = status_of(&top, StatusCounting::default()).await;

    let last = format!("{:04}.txt", untracked_lines::FILE_LIMIT);
    write_file(&top, &last, "three\n");
    let after = status_of(&top, StatusCounting::default()).await;

    assert_eq!(after.untracked, untracked_lines::FILE_LIMIT + 1);
    assert_eq!(after.insertions, before.insertions);
    assert_eq!(after.unscored_files, before.unscored_files);
    assert_ne!(after.marks.contents, before.marks.contents);
}

#[tokio::test]
async fn the_base_moving_moves_only_the_contents_of_marks_counted_from_it() {
    let (_scratch, top) = repository();
    let base = base_of(&top).await;
    let moved = DefaultBranch {
        tip: "0".repeat(40),
        ..base.clone()
    };
    let marks = status_of(&top, StatusCounting::default()).await.marks;

    let before = marks.counted_from(Some(&base));
    let after = marks.counted_from(Some(&moved));

    assert_eq!(after.listing, before.listing);
    assert_ne!(after.contents, before.contents);
    assert_eq!(marks.counted_from(Some(&base)), before);
}

#[tokio::test]
async fn a_tree_nothing_wrote_to_reads_the_same_status_after_git_refreshes_its_index() {
    let (_scratch, top) = repository();
    commit_file(&top, "a.txt", "one\n");
    commit_file(&top, "b.txt", "one\n");
    write_file(&top, "a.txt", "two\n");
    write_file(&top, "new.txt", "new\n");
    let before = status_of(&top, StatusCounting::default()).await;

    write_file(&top, "b.txt", "one\n");
    git_in(&top, &["status"]);
    let after = status_of(&top, StatusCounting::default()).await;

    assert_eq!(after, before);
    assert_ne!(after.marks.listing, 0);
}

#[tokio::test]
async fn a_status_read_never_writes_the_index() {
    let (_scratch, top) = repository();
    commit_file(&top, "README.md", "first\n");
    let index = top.join(".git/index");
    let before = std::fs::metadata(&index).unwrap().modified().unwrap();
    write_file(&top, "README.md", "changed\n");

    let status = status_of(&top, StatusCounting::default()).await;

    assert_eq!(status.unstaged, 1);
    assert_eq!(
        std::fs::metadata(&index).unwrap().modified().unwrap(),
        before
    );
    assert!(!top.join(".git/index.lock").exists());
}

#[tokio::test]
async fn a_line_count_beside_a_touched_file_never_writes_the_index() {
    let (_scratch, top) = repository();
    commit_file(&top, "README.md", "first\n");
    commit_file(&top, "touched.txt", "same\n");
    let index = top.join(".git/index");
    let before = std::fs::metadata(&index).unwrap().ino();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    write_file(&top, "touched.txt", "same\n");
    write_file(&top, "README.md", "changed\n");

    for counting in both_indicators() {
        assert_eq!(status_of(&top, counting).await.unstaged, 1);
    }

    assert_eq!(std::fs::metadata(&index).unwrap().ino(), before);
}

#[tokio::test]
async fn before_the_first_commit_unstaged_lines_count_as_well_as_staged_ones() {
    let scratch = scratch_dir("unborn");
    let top = scratch.path().to_path_buf();
    git_in(&top, &["init", "-q"]);
    write_file(&top, "a.txt", "one\n");
    git_in(&top, &["add", "a.txt"]);
    write_file(&top, "a.txt", "one\ntwo\nthree\n");

    assert_eq!(
        status_of(&top, StatusCounting::default()).await.insertions,
        3
    );
    assert_eq!(status_of(&top, STAGED_ONLY).await.insertions, 1);
}

#[tokio::test]
async fn a_failed_count_since_the_last_commit_never_counts_from_the_empty_tree() {
    let scratch = scratch_dir("fake-git");
    let git = scripted_git(
        scratch.path(),
        "case \"$*\" in\n  *status*) printf '# branch.head main\\0001 .M N... 100644 100644 100644 a b a.txt\\0' ;;\n  *diff-index*) exit 128 ;;\nesac",
    );

    status_with(&git, scratch.path(), StatusCounting::default(), None)
        .await
        .unwrap();

    let calls = logged_calls(scratch.path());
    assert!(
        !calls.iter().any(|it| it.contains("hash-object")),
        "{calls:?}"
    );
}

#[tokio::test]
async fn a_repository_with_no_commit_counts_from_the_empty_tree_without_asking_head() {
    let scratch = scratch_dir("fake-git");
    let top = scratch.path().join("unborn");
    std::fs::create_dir(&top).unwrap();
    git_in(&top, &["init", "-q"]);
    write_file(&top, "new.txt", "one\ntwo\n");
    git_in(&top, &["add", "new.txt"]);
    let git = logging_git(scratch.path());

    let status = status_with(&git, &top, StatusCounting::default(), None)
        .await
        .unwrap();

    assert_eq!(status.insertions, 2);
    let calls = logged_calls(scratch.path());
    assert!(
        !calls
            .iter()
            .any(|it| it.contains("diff-index") && it.ends_with("HEAD")),
        "{calls:?}"
    );
    assert!(
        !calls.iter().any(|it| it.contains("rev-parse")),
        "{calls:?}"
    );
}

#[tokio::test]
async fn a_tree_with_only_new_files_runs_no_tracked_diff() {
    for counting in both_indicators() {
        let (scratch, top) = repository();
        write_file(&top, "new.txt", "new\n");
        let git = logging_git(scratch.path());

        let status = status_with(&git, &top, counting, None).await.unwrap();

        assert_eq!(status.untracked, 1);
        let calls = logged_calls(scratch.path());
        assert!(
            !calls
                .iter()
                .any(|it| it.contains("diff-index") || it.contains("--cached")),
            "{calls:?}"
        );
    }
}

#[tokio::test]
async fn under_staged_only_a_tree_with_nothing_staged_runs_no_tracked_diff() {
    let (scratch, top) = repository();
    commit_file(&top, "README.md", "first\n");
    write_file(&top, "README.md", "changed\n");
    let git = logging_git(scratch.path());

    let status = status_with(&git, &top, STAGED_ONLY, None).await.unwrap();

    assert!(status.is_dirty());
    let calls = logged_calls(scratch.path());
    assert!(!calls.iter().any(|it| it.contains("diff")), "{calls:?}");
}

#[tokio::test]
async fn the_chosen_diff_algorithm_decides_the_counts_for_both_indicators() {
    let (_scratch, top) = repository();
    commit_file(&top, "edited.txt", EDIT_BEFORE);
    write_file(&top, "edited.txt", EDIT_AFTER);
    git_in(&top, &["add", "edited.txt"]);

    for counting in both_indicators() {
        let myers = StatusCounting {
            algorithm: DiffAlgorithm::Myers,
            ..counting
        };
        let histogram = StatusCounting {
            algorithm: DiffAlgorithm::Histogram,
            ..counting
        };
        let myers = status_of(&top, myers).await;
        let histogram = status_of(&top, histogram).await;
        assert_eq!((myers.insertions, myers.deletions), (1, 6));
        assert_eq!((histogram.insertions, histogram.deletions), (8, 13));
    }
}

#[tokio::test]
async fn two_people_with_different_git_settings_see_the_same_counts() {
    let (_scratch, top) = repository();
    write_file(&top, "edited.txt", EDIT_BEFORE);
    write_file(&top, "moved.txt", "one\ntwo\n");
    git_in(&top, &["add", "."]);
    git_in(&top, &["commit", "-q", "-m", "base"]);
    write_file(&top, "edited.txt", EDIT_AFTER);
    git_in(&top, &["add", "edited.txt"]);
    git_in(&top, &["mv", "moved.txt", "renamed.txt"]);
    let mut plain = Vec::new();
    for counting in both_indicators() {
        plain.push(status_of(&top, counting).await);
    }

    for (key, value) in [
        ("diff.algorithm", "myers"),
        ("diff.renames", "copies"),
        ("status.renames", "copies"),
        ("status.showUntrackedFiles", "no"),
    ] {
        git_in(&top, &["config", key, value]);
    }

    for (counting, counted) in both_indicators().into_iter().zip(plain) {
        assert_eq!(status_of(&top, counting).await, counted);
        assert_eq!(counted.changed_files, 3);
        assert_eq!((counted.insertions, counted.deletions), (10, 15));
        assert_eq!(counted.unscored_files, 0);
    }
}

#[tokio::test]
async fn hiding_untracked_files_in_config_never_reads_a_new_file_as_clean() {
    let (_scratch, top) = repository();
    git_in(&top, &["config", "status.showUntrackedFiles", "no"]);
    write_file(&top, "new.txt", "new\n");

    let status = status_of(&top, StatusCounting::default()).await;

    assert_eq!((status.untracked, status.insertions), (1, 1));
}

#[tokio::test]
async fn a_changed_file_and_a_new_one_are_counted_apart_and_the_status_names_the_branch() {
    let (_scratch, top) = repository();
    commit_file(&top, "README.md", "first\n");
    assert!(
        status_of(&top, StatusCounting::default())
            .await
            .is_clean_and_in_sync()
    );

    write_file(&top, "README.md", "changed\n");
    write_file(&top, "scratch.txt", "new\n");
    let dirty = status_of(&top, StatusCounting::default()).await;

    assert_eq!(
        (dirty.unstaged, dirty.untracked, dirty.changed_files),
        (1, 1, 2)
    );
    assert_eq!(dirty.branch.as_deref(), Some("main"));
}

#[tokio::test]
async fn lines_are_counted_against_head_and_in_untracked_files() {
    let (_scratch, top) = repository();
    commit_file(&top, "counted.txt", "a\nb\nc\n");
    let clean = status_of(&top, StatusCounting::default()).await;
    assert_eq!((clean.insertions, clean.deletions), (0, 0));

    write_file(&top, "counted.txt", "a\nx\ny\nz\n");
    write_file(&top, "loose.txt", "untracked\n");
    let dirty = status_of(&top, StatusCounting::default()).await;

    assert_eq!((dirty.insertions, dirty.deletions), (4, 2));
}

#[tokio::test]
async fn a_mode_change_and_a_new_binary_file_count_as_files_with_no_lines() {
    let (_scratch, top) = repository();
    commit_file(&top, "run.sh", "echo hi\n");
    set_mode(&top.join("run.sh"), 0o755);
    std::fs::write(top.join("icon.png"), [0x89, 0x50, 0, 1]).unwrap();

    let status = status_of(&top, StatusCounting::default()).await;

    assert_eq!((status.insertions, status.deletions), (0, 0));
    assert_eq!(status.unscored_files, 2);
}

#[tokio::test]
async fn each_file_in_an_untracked_directory_is_counted_with_its_lines() {
    let (_scratch, top) = repository();
    write_file(&top, "fresh/one.txt", "a\nb\n");
    write_file(&top, "fresh/two.txt", "c\nd\n");

    let status = status_of(&top, StatusCounting::default()).await;

    assert_eq!((status.untracked, status.changed_files), (2, 2));
    assert_eq!((status.insertions, status.unscored_files), (4, 0));
}

#[tokio::test]
async fn new_files_are_those_status_shows_with_every_file_shown_a_nested_repository_as_one() {
    let (_scratch, top) = repository();
    commit_file(&top, ".gitignore", "*.log\nbuild/\n");
    for file in ["deep/er/one.txt", "deep/skip.log", "build/out.o", "top.txt"] {
        write_file(&top, file, "x\n");
    }
    upstream_at(&top.join("nested"));
    let shown = git_in(
        &top,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    );
    let mut shown: Vec<PathBuf> = shown
        .split('\0')
        .filter_map(|record| record.strip_prefix("?? "))
        .map(PathBuf::from)
        .collect();

    let (count, mut listed) = untracked_files(&git_for_tests(), &top, 10).await.unwrap();

    shown.sort();
    listed.sort();
    assert_eq!(listed, shown);
    assert_eq!(count, 3);
    assert!(shown.contains(&PathBuf::from("nested/")));
}

#[tokio::test]
async fn new_files_past_the_number_kept_are_counted_and_an_odd_name_is_kept_whole() {
    let (_scratch, top) = repository();
    let odd = " a\tb\r\nc ";
    write_file(&top, odd, "x\n");
    write_file(&top, "later.txt", "x\n");

    let listed = untracked_files(&git_for_tests(), &top, 1).await;

    assert_eq!(listed, Some((2, vec![PathBuf::from(odd)])));
}

#[tokio::test]
async fn new_files_git_will_not_list_are_still_counted_as_status_saw_them() {
    let (scratch, top) = repository();
    write_file(&top, "new/one.txt", "x\n");
    write_file(&top, "new/two.txt", "x\n");
    let git = git_failing_at(scratch.path(), "*ls-files*");

    let status = status_with(&git, &top, StatusCounting::default(), None)
        .await
        .unwrap();

    assert!(status.is_dirty());
    assert_eq!(status.untracked, 1);
}

#[tokio::test]
async fn new_files_are_listed_only_where_status_saw_one() {
    for counting in both_indicators() {
        let (scratch, top) = repository();
        commit_file(&top, "a.txt", "a\n");
        write_file(&top, "a.txt", "b\n");
        let git = logging_git(scratch.path());

        status_with(&git, &top, counting, None).await.unwrap();

        let calls = logged_calls(scratch.path());
        assert!(!calls.is_empty());
        assert!(!calls.iter().any(|it| it.contains("ls-files")), "{calls:?}");
    }
}

#[tokio::test]
async fn a_conflicted_file_is_not_counted_as_a_file_with_no_lines() {
    let (_scratch, top) = repository();
    commit_file(&top, "f.txt", "a\nb\n");
    git_in(&top, &["checkout", "-q", "-b", "other"]);
    commit_file(&top, "f.txt", "x\nb\n");
    git_in(&top, &["checkout", "-q", "main"]);
    commit_file(&top, "f.txt", "y\nb\n");
    try_git(&top, &["merge", "other"]);

    let staged = status_of(&top, STAGED_ONLY).await;

    assert_eq!((staged.conflicted, staged.unscored_files), (1, 0));
}

#[tokio::test]
async fn staged_only_counts_the_index_and_no_untracked_file() {
    let (_scratch, top) = repository();
    commit_file(&top, "counted.txt", "a\nb\nc\n");
    write_file(&top, "counted.txt", "a\nx\ny\nz\n");
    write_file(&top, "loose.txt", "untracked\n");

    let before = status_of(&top, STAGED_ONLY).await;
    assert_eq!(
        (before.insertions, before.deletions, before.unscored_files),
        (0, 0, 0)
    );

    git_in(&top, &["add", "counted.txt"]);
    let staged = status_of(&top, STAGED_ONLY).await;
    assert_eq!((staged.insertions, staged.deletions), (3, 2));
}

#[tokio::test]
async fn a_branch_never_pushed_counts_its_commits_beyond_the_base_as_ahead() {
    let (_scratch, top) = repository();
    git_in(&top, &["checkout", "-q", "-b", "feat"]);
    commit_file(&top, "a.txt", "a\n");
    commit_file(&top, "b.txt", "b\n");
    let base = base_of(&top).await;

    let status = status_with(
        &git_for_tests(),
        &top,
        StatusCounting::default(),
        Some(&base),
    )
    .await
    .unwrap();

    assert_eq!((status.upstream.as_deref(), status.ahead), (None, 2));
}

#[tokio::test]
async fn a_changed_branch_counts_its_commits_past_its_upstream_else_past_the_base() {
    for (sets_upstream, upstream, ahead) in [(false, None, 2), (true, Some("origin/feat"), 1)] {
        let (_scratch, top) = repository();
        add_remote(&top, "origin");
        git_in(&top, &["checkout", "-q", "-b", "feat"]);
        commit_file(&top, "a.txt", "a\n");
        if sets_upstream {
            git_in(&top, &["push", "-q", "-u", "origin", "feat"]);
        }
        commit_file(&top, "b.txt", "b\n");
        write_file(&top, "a.txt", "changed\n");
        let base = base_of(&top).await;

        let counting = StatusCounting::default();
        let status = status_with(&git_for_tests(), &top, counting, Some(&base))
            .await
            .unwrap();

        assert_eq!(
            (status.upstream.as_deref(), status.ahead),
            (upstream, ahead)
        );
        assert!(status.is_dirty());
    }
}

#[tokio::test]
async fn a_branch_pushed_without_an_upstream_counts_only_commits_no_remote_has() {
    let (_scratch, top) = repository();
    add_remote(&top, "origin");
    git_in(&top, &["push", "-q", "origin", "main"]);
    git_in(&top, &["checkout", "-q", "-b", "feat"]);
    commit_file(&top, "a.txt", "a\n");
    git_in(&top, &["push", "-q", "origin", "feat"]);
    commit_file(&top, "b.txt", "b\n");
    let base = base_of(&top).await;

    let status = status_with(
        &git_for_tests(),
        &top,
        StatusCounting::default(),
        Some(&base),
    )
    .await
    .unwrap();

    assert_eq!(status.ahead, 1);
}

#[tokio::test]
async fn a_failed_count_past_the_base_fails_the_read_rather_than_reporting_none_ahead() {
    let (_scratch, top) = repository();
    git_in(&top, &["checkout", "-q", "-b", "feat"]);
    let mut base = base_of(&top).await;
    base.full_name = "refs/heads/missing".to_owned();

    let read = status_with(
        &git_for_tests(),
        &top,
        StatusCounting::default(),
        Some(&base),
    )
    .await;

    assert!(read.is_err());
}

#[tokio::test]
async fn the_base_itself_and_a_branch_with_no_commits_yet_are_not_counted_past_the_base() {
    let (_scratch, top) = repository();
    let base = base_of(&top).await;
    let on_base = status_with(
        &git_for_tests(),
        &top,
        StatusCounting::default(),
        Some(&base),
    )
    .await
    .unwrap();
    assert_eq!(on_base.ahead, 0);

    git_in(&top, &["checkout", "-q", "--orphan", "fresh"]);
    let unborn = status_with(
        &git_for_tests(),
        &top,
        StatusCounting::default(),
        Some(&base),
    )
    .await
    .unwrap();
    assert!(unborn.is_unborn);
    assert_eq!(unborn.ahead, 0);
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn an_untracked_file_whose_name_is_not_utf8_has_its_lines_counted() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let (_scratch, top) = repository();
    commit_file(&top, "README.md", "first\n");
    let odd = top.join(OsStr::from_bytes(b"caf\xe9.txt"));
    std::fs::write(odd, "one\ntwo\nthree\n").unwrap();

    let status = status_of(&top, StatusCounting::default()).await;

    assert_eq!((status.untracked, status.insertions), (1, 3));
    assert_eq!(status.unscored_files, 0);
}

#[tokio::test]
async fn a_stopped_merge_or_rebase_is_named_until_it_ends_with_its_conflicts_counted() {
    for &method in UpdateMethod::ALL {
        let (_scratch, top) = repository();
        clashing_branches(&top);
        let word = method.subcommand();

        assert_eq!(
            unfinished_after(&top, &[word, "main"]).await,
            (Some(method), 1)
        );
        assert_eq!(
            unfinished_after(&top, &["add", "README.md"]).await,
            (Some(method), 0)
        );
        assert_eq!(unfinished_after(&top, &[word, "--abort"]).await, (None, 0));
    }
}

#[tokio::test]
async fn a_rebase_stopped_with_nothing_changed_is_named_too() {
    let (_scratch, top) = repository();
    clashing_branches(&top);

    let stopped = unfinished_after(
        &top,
        &["rebase", "--force-rebase", "--exec", "false", "HEAD~1"],
    );

    assert_eq!(stopped.await, (Some(UpdateMethod::Rebase), 0));
    assert!(!status_of(&top, StatusCounting::default()).await.is_dirty());
}

#[tokio::test]
async fn a_stopped_cherry_pick_is_no_unfinished_update() {
    let (_scratch, top) = repository();
    clashing_branches(&top);

    assert_eq!(
        unfinished_after(&top, &["cherry-pick", "main"]).await,
        (None, 1)
    );
}

#[tokio::test]
async fn a_new_folder_counts_each_file_in_it_as_the_sidebar_badge_does() {
    let (_scratch, top) = repository();
    std::fs::create_dir_all(top.join("new/deeper")).unwrap();
    for file in ["new/a.txt", "new/b.txt", "new/deeper/c.txt", "loose.txt"] {
        std::fs::write(top.join(file), "new").unwrap();
    }
    std::fs::write(top.join("tracked.txt"), "one").unwrap();
    git_in(&top, &["add", "tracked.txt"]);

    let count = changed_file_count(&git_for_tests(), &top).await;

    assert_eq!(count, Ok(5));
}

#[tokio::test]
async fn a_staged_rename_counts_both_its_paths_whatever_its_old_name_spells() {
    let (_scratch, top) = repository();
    std::fs::write(top.join("abc.txt"), "a\n").unwrap();
    std::fs::write(top.join("ab c.txt"), "b\n").unwrap();
    git_in(&top, &["add", "."]);
    git_in(&top, &["commit", "-q", "-m", "two files"]);
    git_in(&top, &["mv", "abc.txt", "one.txt"]);
    git_in(&top, &["mv", "ab c.txt", "two.txt"]);

    let count = changed_file_count(&git_for_tests(), &top).await;

    assert_eq!(count, Ok(4));
}
