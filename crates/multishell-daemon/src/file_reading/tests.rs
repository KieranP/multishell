use std::path::Path;

use multishell_git::test_repository::{
    commit_files, git_directory_files, git_for_tests, git_in, repository, scripted_git, write_file,
};
use multishell_test_support::scratch::{scratch_dir, set_mode};

use super::*;

fn head() -> FileReadOrder {
    FileReadOrder {
        since: ChangesSince::Head,
        algorithm: DiffAlgorithm::Histogram,
    }
}

fn since(base: &str) -> FileReadOrder {
    FileReadOrder {
        since: ChangesSince::BranchedFrom(base.to_owned()),
        algorithm: DiffAlgorithm::Histogram,
    }
}

async fn read(top: &Path, path: &str, order: &FileReadOrder) -> FileRead {
    read_file(
        &git_for_tests(),
        top,
        path,
        order,
        DrawnImages::Elsewhere,
        None,
    )
    .await
}

fn lines(read: &FileRead) -> &[DiffLine] {
    match &read.content {
        FileContent::Text { lines, .. } => lines,
        other => panic!("not text: {other:?}"),
    }
}

fn texts(read: &FileRead) -> Vec<&str> {
    lines(read).iter().map(|it| it.text.as_str()).collect()
}

fn kinds(read: &FileRead) -> Vec<LineKind> {
    lines(read).iter().map(|it| it.kind).collect()
}

use LineKind::{Added, Context, Removed};

#[tokio::test]
async fn a_modified_file_shows_every_line_with_its_changes_and_staged_ones_marked() {
    let (_scratch, top) = repository();
    commit_files(&top, &[("a.txt", "one\ntwo\nthree\n")], "seed");
    write_file(&top, "a.txt", b"ONE\ntwo\nthree\n");
    git_in(&top, &["add", "a.txt"]);
    write_file(&top, "a.txt", b"ONE\ntwo\nthree\nfour\n");

    let read = read(&top, "a.txt", &head()).await;

    assert_eq!(texts(&read), ["one", "ONE", "two", "three", "four"]);
    assert_eq!(kinds(&read), [Removed, Added, Context, Context, Added]);
    let staged: Vec<bool> = lines(&read).iter().map(|it| it.is_staged).collect();
    assert_eq!(staged, [true, true, false, false, false]);
}

#[tokio::test]
async fn a_blank_line_is_shown_though_the_users_git_is_told_to_leave_its_marker_out() {
    let (_scratch, top) = repository();
    commit_files(&top, &[("a.txt", "one\n\nthree\n")], "seed");
    git_in(&top, &["config", "diff.suppressBlankEmpty", "true"]);
    write_file(&top, "a.txt", b"one\n\nTHREE\n");

    let read = read(&top, "a.txt", &head()).await;

    assert_eq!(texts(&read), ["one", "", "three", "THREE"]);
}

#[tokio::test]
async fn since_the_base_a_file_shows_what_its_branch_committed_with_no_staging_marked() {
    let (_scratch, top) = repository();
    commit_files(&top, &[("a.txt", "one\n"), ("gone.txt", "gone\n")], "seed");
    git_in(&top, &["checkout", "-q", "-b", "work"]);
    commit_files(&top, &[("a.txt", "one\ntwo\n")], "work");
    git_in(&top, &["rm", "-q", "gone.txt"]);
    git_in(&top, &["commit", "-q", "-m", "drop"]);
    write_file(&top, "a.txt", b"one\ntwo\nthree\n");

    let edited = read(&top, "a.txt", &since("main")).await;
    let deleted = read(&top, "gone.txt", &since("main")).await;

    assert_eq!(kinds(&edited), [Context, Added, Added]);
    assert!(matches!(
        edited.content,
        FileContent::Text {
            marks_staging: false,
            ..
        }
    ));
    assert!(deleted.is_file_gone);
    assert_eq!(kinds(&deleted), [Removed]);
}

#[tokio::test]
async fn on_the_base_itself_a_branch_tab_still_marks_what_is_staged() {
    let (_scratch, top) = repository();
    commit_files(&top, &[("a.txt", "one\n")], "seed");
    git_in(&top, &["checkout", "-q", "-b", "work"]);
    write_file(&top, "a.txt", b"one\ntwo\n");
    git_in(&top, &["add", "a.txt"]);

    let read = read(&top, "a.txt", &since("main")).await;

    assert!(matches!(
        read.content,
        FileContent::Text {
            marks_staging: true,
            ..
        }
    ));
    let staged: Vec<bool> = lines(&read).iter().map(|it| it.is_staged).collect();
    assert_eq!(staged, [false, true]);
}

#[tokio::test]
async fn since_the_base_a_file_the_branch_added_then_deleted_shows_heads_text_removed() {
    let (_scratch, top) = repository();
    git_in(&top, &["checkout", "-q", "-b", "work"]);
    commit_files(&top, &[("new.txt", "new\n")], "add");
    std::fs::remove_file(top.join("new.txt")).unwrap();

    let read = read(&top, "new.txt", &since("main")).await;

    assert!(read.is_file_gone);
    assert_eq!(kinds(&read), [Removed]);
}

#[tokio::test]
async fn since_the_base_a_file_the_branch_deleted_and_wrote_again_is_every_line_added() {
    let (_scratch, top) = repository();
    commit_files(&top, &[("a.txt", "one\n")], "seed");
    git_in(&top, &["checkout", "-q", "-b", "work"]);
    git_in(&top, &["rm", "-q", "a.txt"]);
    git_in(&top, &["commit", "-q", "-m", "drop"]);
    write_file(&top, "a.txt", b"again\n");

    let read = read(&top, "a.txt", &since("main")).await;

    assert_eq!(texts(&read), ["again"]);
    assert_eq!(kinds(&read), [Added]);
}

#[cfg(target_os = "macos")]
fn ignores_case(top: &Path) -> bool {
    write_file(top, "Case probe", b"");
    let is_ignored = top.join("case probe").exists();
    std::fs::remove_file(top.join("Case probe")).unwrap();
    is_ignored
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn the_name_a_case_only_rename_left_is_gone_with_its_lines_removed() {
    for (from, to, old_path) in [
        ("Foo.txt", "foo.txt", "Foo.txt"),
        ("Src", "src", "Src/a.txt"),
    ] {
        let (_scratch, top) = repository();
        if !ignores_case(&top) {
            return;
        }
        commit_files(&top, &[(old_path, "one\ntwo\n")], "seed");
        git_in(&top, &["mv", from, "moving"]);
        git_in(&top, &["mv", "moving", to]);

        let read = read(&top, old_path, &head()).await;

        assert!(read.is_file_gone, "{old_path}");
        assert_eq!(kinds(&read), [Removed, Removed], "{old_path}");
    }
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn a_file_renamed_by_case_outside_git_still_shows_under_the_name_git_has() {
    let (_scratch, top) = repository();
    if !ignores_case(&top) {
        return;
    }
    commit_files(&top, &[("Foo.txt", "one\n")], "seed");
    std::fs::rename(top.join("Foo.txt"), top.join("foo.txt")).unwrap();

    let read = read(&top, "Foo.txt", &head()).await;

    assert!(!read.is_file_gone);
    assert_eq!(texts(&read), ["one"]);
    assert_eq!(kinds(&read), [Context]);
}

#[tokio::test]
async fn a_file_git_never_had_that_is_gone_is_missing() {
    let (_scratch, top) = repository();

    let read = read(&top, "never.txt", &since("main")).await;

    assert_eq!(
        read,
        FileRead {
            change: Some(ChangeKind::Deleted),
            ..FileRead::of(FileContent::Missing, true)
        }
    );
}

#[tokio::test]
async fn a_tab_on_a_branch_sharing_no_history_with_the_base_counts_from_head() {
    let (_scratch, top) = repository();
    commit_files(&top, &[("a.txt", "one\n")], "seed");
    git_in(&top, &["checkout", "-q", "--orphan", "lonely"]);
    git_in(&top, &["commit", "-q", "-m", "alone"]);
    write_file(&top, "a.txt", b"one\ntwo\n");

    let read = read(&top, "a.txt", &since("main")).await;

    assert_eq!(kinds(&read), [Context, Added]);
}

#[tokio::test]
async fn a_merge_base_past_a_shallow_clones_cut_is_unreadable_and_not_an_unshared_history() {
    let (scratch, top) = repository();
    git_in(&top, &["checkout", "-q", "-b", "feature"]);
    commit_files(&top, &[("a.txt", "one\n")], "feature");
    git_in(&top, &["checkout", "-q", "main"]);
    commit_files(&top, &[("main.txt", "one\n")], "main");
    let clone = scratch.path().join("shallow");
    let origin = format!("file://{}", top.display());
    git_in(
        &top,
        &[
            "clone",
            "-q",
            "--depth",
            "1",
            "--no-single-branch",
            "-b",
            "feature",
            &origin,
            clone.to_str().unwrap(),
        ],
    );
    let since_main = since("refs/remotes/origin/main");

    let cut = read(&clone, "a.txt", &since_main).await;
    git_in(&clone, &["fetch", "-q", "--unshallow"]);
    let whole = read(&clone, "a.txt", &since_main).await;

    assert_eq!(cut, FileRead::of(FileContent::Unreadable, false));
    assert_eq!(kinds(&whole), [Added]);
}

#[tokio::test]
async fn a_merge_base_git_cannot_read_is_unreadable_rather_than_a_guess() {
    let (_scratch, top) = repository();
    commit_files(&top, &[("a.txt", "one\n")], "seed");

    let read = read(&top, "a.txt", &since("refs/heads/no-such-branch")).await;

    assert_eq!(read, FileRead::of(FileContent::Unreadable, false));
}

#[tokio::test]
async fn an_ignored_file_taken_out_of_the_index_shows_its_lines_removed_as_the_list_does() {
    let (_scratch, top) = repository();
    commit_files(&top, &[(".gitignore", "*.log\n")], "ignore");
    write_file(&top, "debug.log", b"x\n");
    git_in(&top, &["add", "-f", "debug.log"]);
    git_in(&top, &["commit", "-q", "-m", "forced"]);
    git_in(&top, &["rm", "-q", "--cached", "debug.log"]);

    let read = read(&top, "debug.log", &head()).await;

    assert_eq!(kinds(&read), [Removed]);
    assert!(!read.is_file_gone);
}

#[tokio::test]
async fn a_tracked_file_taken_out_of_the_index_but_not_ignored_is_every_line_added() {
    let (_scratch, top) = repository();
    commit_files(&top, &[("a.txt", "one\n")], "seed");
    git_in(&top, &["rm", "-q", "--cached", "a.txt"]);

    let read = read(&top, "a.txt", &head()).await;

    assert_eq!(kinds(&read), [Added]);
}

#[tokio::test]
async fn a_link_taken_out_of_the_index_is_the_new_file_it_is_wherever_it_leads() {
    for target in ["target.txt", "nowhere.txt", "../linked"] {
        let (_scratch, top) = repository();
        commit_files(&top, &[("linked/target.txt", "one\n")], "seed");
        std::os::unix::fs::symlink(target, top.join("linked/link.txt")).unwrap();
        git_in(&top, &["add", "."]);
        git_in(&top, &["commit", "-q", "-m", "link"]);
        git_in(&top, &["rm", "-q", "--cached", "linked/link.txt"]);

        let read = read(&top, "linked/link.txt", &head()).await;

        assert!(!read.is_file_gone, "{target}");
        assert_eq!(texts(&read), [target]);
        assert_eq!(kinds(&read), [Added], "{target}");
    }
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn the_name_a_case_only_rename_of_a_link_left_is_gone() {
    for target in ["target.txt", "nowhere.txt"] {
        let (_scratch, top) = repository();
        if !ignores_case(&top) {
            return;
        }
        commit_files(&top, &[("target.txt", "one\n")], "seed");
        std::os::unix::fs::symlink(target, top.join("Link.txt")).unwrap();
        git_in(&top, &["add", "."]);
        git_in(&top, &["commit", "-q", "-m", "link"]);
        git_in(&top, &["mv", "Link.txt", "moving"]);
        git_in(&top, &["mv", "moving", "link.txt"]);

        let read = read(&top, "Link.txt", &head()).await;

        assert!(read.is_file_gone, "{target}");
        assert_eq!(kinds(&read), [Removed], "{target}");
    }
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn a_file_stored_decomposed_and_taken_out_of_the_index_is_there_under_gits_name() {
    let (_scratch, top) = repository();
    write_file(&top, "cafe\u{301}/re\u{301}sume\u{301}.txt", b"one\n");
    git_in(&top, &["add", "."]);
    git_in(&top, &["commit", "-q", "-m", "seed"]);
    git_in(&top, &["rm", "-rq", "--cached", "."]);

    let read = read(&top, "caf\u{e9}/r\u{e9}sum\u{e9}.txt", &head()).await;

    assert_eq!(kinds(&read), [Added]);
    assert!(!read.is_file_gone);
}

#[tokio::test]
async fn a_deletion_staged_with_git_rm_marks_its_removed_lines_staged() {
    let (_scratch, top) = repository();
    commit_files(&top, &[("a.txt", "one\ntwo\n")], "seed");
    git_in(&top, &["rm", "-q", "a.txt"]);

    let read = read(&top, "a.txt", &head()).await;

    assert!(read.is_file_gone);
    assert!(lines(&read).iter().all(|it| it.is_staged));
}

#[tokio::test]
async fn a_removed_submodule_is_missing_and_a_file_in_its_place_is_every_line_added() {
    let (_scratch, top) = repository();
    commit_files(&top, &[("a.txt", "one\n")], "seed");
    let module = "160000,1234567890123456789012345678901234567890,module";
    git_in(&top, &["update-index", "--add", "--cacheinfo", module]);
    git_in(&top, &["commit", "-q", "-m", "module"]);
    git_in(&top, &["rm", "-q", "--cached", "module"]);

    let removed = read(&top, "module", &head()).await;
    assert_eq!(removed.content, FileContent::Missing);
    assert!(removed.is_file_gone);

    write_file(&top, "module", b"a\nb\n");
    assert_eq!(kinds(&read(&top, "module", &head()).await), [Added, Added]);
}

#[tokio::test]
async fn an_untracked_file_is_every_line_added_and_an_unchanged_one_is_plain() {
    let (_scratch, top) = repository();
    commit_files(&top, &[("same.txt", "same\n")], "seed");
    write_file(&top, "new.txt", b"a\nb\n");

    assert_eq!(kinds(&read(&top, "new.txt", &head()).await), [Added, Added]);
    assert_eq!(kinds(&read(&top, "same.txt", &head()).await), [Context]);
}

#[tokio::test]
async fn a_new_file_git_ignores_is_shown_as_it_is() {
    let (_scratch, top) = repository();
    commit_files(&top, &[(".gitignore", "*.log\n")], "ignore");
    write_file(&top, "debug.log", b"x\n");

    assert_eq!(kinds(&read(&top, "debug.log", &head()).await), [Context]);
}

#[tokio::test]
async fn a_deleted_latin1_files_committed_text_is_decoded_as_a_text_editor_would() {
    let (_scratch, top) = repository();
    write_file(&top, "l.txt", b"caf\xe9\n");
    git_in(&top, &["add", "l.txt"]);
    git_in(&top, &["commit", "-q", "-m", "latin"]);
    std::fs::remove_file(top.join("l.txt")).unwrap();

    assert_eq!(texts(&read(&top, "l.txt", &head()).await), ["café"]);
}

#[tokio::test]
async fn a_binary_file_a_mode_change_and_a_file_too_large_each_say_so() {
    let (_scratch, top) = repository();
    commit_files(&top, &[("run.sh", "echo\n")], "seed");
    write_file(&top, "blob.bin", b"\0\x01\x02");
    set_mode(&top.join("run.sh"), 0o755);
    write_file(&top, "big.txt", vec![b'a'; TEXT_SIZE_LIMIT as usize + 1]);

    let binary = read(&top, "blob.bin", &head()).await;
    let mode = read(&top, "run.sh", &head()).await;
    let large = read(&top, "big.txt", &head()).await;

    assert_eq!(binary.content, FileContent::Binary { bytes: 3 });
    assert!(matches!(
        mode.content,
        FileContent::Text {
            has_mode_change: true,
            ..
        }
    ));
    assert_eq!(
        large.content,
        FileContent::TooLarge {
            bytes: TEXT_SIZE_LIMIT + 1
        }
    );
}

#[tokio::test]
async fn a_small_file_whose_last_commit_is_too_large_is_never_diffed() {
    let (_scratch, top) = repository();
    let large = "a".repeat(TEXT_SIZE_LIMIT as usize + 1);
    commit_files(&top, &[("a.txt", large.as_str())], "large");
    write_file(&top, "a.txt", b"small\n");

    let read = read(&top, "a.txt", &head()).await;

    assert_eq!(
        read.content,
        FileContent::TooLarge {
            bytes: TEXT_SIZE_LIMIT + 1
        }
    );
}

#[tokio::test]
async fn before_the_first_commit_a_staged_file_is_every_line_added() {
    let scratch = scratch_dir("unborn");
    let top = scratch.path();
    git_in(top, &["init", "-q"]);
    write_file(top, "a.txt", b"one\n");
    git_in(top, &["add", "a.txt"]);

    let read = read(top, "a.txt", &head()).await;

    assert_eq!(kinds(&read), [Added]);
    assert!(lines(&read)[0].is_staged);
}

#[tokio::test]
async fn a_name_that_looks_like_a_pattern_is_read_literally() {
    let (_scratch, top) = repository();
    commit_files(&top, &[("[ab].txt", "x\n"), ("a.txt", "a\n")], "seed");
    write_file(&top, "a.txt", b"changed\n");

    assert_eq!(kinds(&read(&top, "[ab].txt", &head()).await), [Context]);
}

#[tokio::test]
async fn a_new_file_named_like_a_pathspec_is_every_line_added() {
    let (_scratch, top) = repository();
    commit_files(&top, &[("a.txt", "a\n")], "seed");
    write_file(&top, ":!x", b"new\n");

    assert_eq!(kinds(&read(&top, ":!x", &head()).await), [Added]);
}

#[tokio::test]
async fn an_image_with_a_changed_copy_brings_both_and_an_unchanged_one_only_its_own() {
    let (_scratch, top) = repository();
    write_file(&top, "logo.png", b"\x89PNG\r\n\x1a\nfirst\0");
    write_file(&top, "same.png", b"\x89PNG\r\n\x1a\nsame\0");
    git_in(&top, &["add", "logo.png", "same.png"]);
    git_in(&top, &["commit", "-q", "-m", "images"]);
    write_file(&top, "logo.png", b"\x89PNG\r\n\x1a\nsecond\0");

    let changed = read(&top, "logo.png", &head()).await;
    let same = read(&top, "same.png", &head()).await;

    let FileContent::Image { on_disk, committed } = changed.content else {
        panic!("not an image");
    };
    assert_eq!(on_disk.unwrap().0, b"\x89PNG\r\n\x1a\nsecond\0");
    let first = ImageBytes(b"\x89PNG\r\n\x1a\nfirst\0".to_vec());
    assert!(matches!(committed, CommittedImage::Bytes { bytes, .. } if bytes == first));
    assert!(matches!(
        same.content,
        FileContent::Image {
            committed: CommittedImage::SameAsOnDisk { .. },
            ..
        }
    ));
}

#[tokio::test]
async fn a_committed_image_the_app_holds_is_neither_read_nor_sent_until_another_is_committed() {
    let (_scratch, top) = repository();
    let commit_logo = |bytes: &[u8]| {
        write_file(&top, "logo.png", bytes);
        git_in(&top, &["add", "logo.png"]);
        git_in(&top, &["commit", "-q", "-m", "logo"]);
    };
    let committed_beside = async |git: &Path, held: Option<&str>| {
        let drawn = DrawnImages::Elsewhere;
        let read = read_file(git, &top, "logo.png", &head(), drawn, held).await;
        match read.content {
            FileContent::Image { committed, .. } => committed,
            other => panic!("not an image: {other:?}"),
        }
    };
    let git = git_for_tests();
    commit_logo(b"\x89PNG\r\n\x1a\nfirst\0");
    let as_committed = committed_beside(&git, None).await;
    write_file(&top, "logo.png", b"\x89PNG\r\n\x1a\nedited\0");
    let CommittedImage::Bytes { object, .. } = committed_beside(&git, None).await else {
        panic!("no committed copy");
    };
    let same = CommittedImage::SameAsOnDisk {
        object: object.clone(),
    };
    assert_eq!(as_committed, same);

    let folder = scratch_dir("file-reading");
    let reading_no_blob = git_refusing("cat-file blob", folder.path());
    let held = committed_beside(&reading_no_blob, Some(&object)).await;
    assert_eq!(held, CommittedImage::AsHeld);

    commit_logo(b"\x89PNG\r\n\x1a\nsecond\0");
    write_file(&top, "logo.png", b"\x89PNG\r\n\x1a\nthird\0");
    let moved = committed_beside(&git, Some(&object)).await;
    let second = ImageBytes(b"\x89PNG\r\n\x1a\nsecond\0".to_vec());
    assert!(matches!(moved, CommittedImage::Bytes { bytes, .. } if bytes == second));
}

fn git_refusing(refused: &str, folder: &Path) -> std::path::PathBuf {
    let body = format!("case \"$*\" in *\"{refused}\"*) exit 2;; esac\nexec \"$GIT\" \"$@\"");
    scripted_git(folder, &body)
}

#[tokio::test]
async fn a_text_file_whose_git_run_fails_is_unreadable_rather_than_new_unchanged_or_removed() {
    let (_scratch, top) = repository();
    let seed = [("edited.txt", "one\n"), ("untracked_now.txt", "one\n")];
    commit_files(&top, &seed, "seed");
    commit_files(&top, &[("gone.txt", "one\n")], "gone");
    write_file(&top, "edited.txt", b"one\ntwo\n");
    git_in(&top, &["rm", "-q", "--cached", "untracked_now.txt"]);
    write_file(&top, "new.txt", b"one\n");
    std::fs::remove_file(top.join("gone.txt")).unwrap();

    for (refused, path, is_file_gone) in [
        ("cat-file -s", "edited.txt", false),
        ("diff-index", "edited.txt", false),
        ("diff-index", "gone.txt", true),
        ("check-ignore", "new.txt", false),
        ("check-ignore", "untracked_now.txt", false),
    ] {
        let folder = scratch_dir("file-reading");
        let git = git_refusing(refused, folder.path());

        let read = read_file(&git, &top, path, &head(), DrawnImages::Elsewhere, None).await;

        assert_eq!(read.content, FileContent::Unreadable, "{refused} {path}");
        assert_eq!(read.is_file_gone, is_file_gone, "{refused} {path}");
    }
}

#[tokio::test]
async fn an_image_whose_committed_copy_git_could_not_read_says_so_beside_the_file() {
    let (_scratch, top) = repository();
    write_file(&top, "logo.png", b"\x89PNG\r\n\x1a\nfirst\0");
    git_in(&top, &["add", "logo.png"]);
    git_in(&top, &["commit", "-q", "-m", "logo"]);
    let edited = b"\x89PNG\r\n\x1a\nsecond\0";
    write_file(&top, "logo.png", edited);

    for refused in ["cat-file blob", "cat-file -s", "rev-parse"] {
        let folder = scratch_dir("file-reading");
        let git = git_refusing(refused, folder.path());

        let read = read_file(
            &git,
            &top,
            "logo.png",
            &head(),
            DrawnImages::Elsewhere,
            None,
        )
        .await;

        let expected = FileContent::Image {
            on_disk: Some(ImageBytes(edited.to_vec())),
            committed: CommittedImage::Unreadable,
        };
        assert_eq!(read.content, expected, "{refused}");
    }
}

#[tokio::test]
async fn an_image_name_holding_text_reads_as_text() {
    let (_scratch, top) = repository();
    write_file(&top, "note.png", b"just text\n");

    assert_eq!(texts(&read(&top, "note.png", &head()).await), ["just text"]);

    write_file(&top, "note.png", b"caf\xe9 au lait\n");
    assert_eq!(
        texts(&read(&top, "note.png", &head()).await),
        ["café au lait"]
    );
}

#[tokio::test]
async fn a_deleted_image_whose_committed_copy_is_text_shows_that_text_removed() {
    let (_scratch, top) = repository();
    commit_files(
        &top,
        &[("logo.png", "version 1\noid sha256:0\n")],
        "pointer",
    );
    std::fs::remove_file(top.join("logo.png")).unwrap();

    let read = read(&top, "logo.png", &head()).await;

    assert!(read.is_file_gone);
    assert_eq!(texts(&read), ["version 1", "oid sha256:0"]);
    assert_eq!(kinds(&read), [Removed, Removed]);
}

#[tokio::test]
async fn a_click_opens_text_and_images_and_refuses_what_is_neither() {
    let (_scratch, top) = repository();
    commit_files(&top, &[("gone.txt", "was here\n")], "seed");
    std::fs::remove_file(top.join("gone.txt")).unwrap();
    write_file(&top, "a.rs", b"fn main() {}\n");
    write_file(&top, "pic.png", b"\x89PNG\0");
    write_file(&top, "blob.bin", b"\0\0");
    write_file(&top, "spec.pdf", b"%PDF-1.7\n");
    let git = git_for_tests();

    let opening = |path: &'static str| {
        let (git, top) = (git.clone(), top.clone());
        async move { file_opening(&git, &top, path, DrawnImages::Elsewhere).await }
    };

    assert_eq!(
        opening("a.rs").await,
        FileOpening::Text {
            path: "a.rs".to_owned()
        }
    );
    assert_eq!(
        opening("pic.png").await,
        FileOpening::Image {
            path: "pic.png".to_owned()
        }
    );
    assert_eq!(opening("blob.bin").await, FileOpening::Refused);
    assert_eq!(
        opening("gone.txt").await,
        FileOpening::Text {
            path: "gone.txt".to_owned()
        }
    );
    assert_eq!(opening("never.txt").await, FileOpening::Refused);
    assert_eq!(
        opening("spec.pdf").await,
        FileOpening::DefaultApplication {
            file: top.join("spec.pdf")
        }
    );
}

#[tokio::test]
async fn a_shift_jis_files_removed_lines_and_a_deleted_ones_read_as_the_file_does() {
    let (_scratch, top) = repository();
    let old = "// 初期化する\nint x = 0;\n// 表示\n";
    let new = "// 設定を読み込む\nint x = 0;\n// 表示\n";
    let shift_jis = |text| encoding_rs::SHIFT_JIS.encode(text).0.into_owned();
    write_file(&top, "main.c", shift_jis(old));
    write_file(&top, "gone.c", shift_jis(old));
    git_in(&top, &["add", "."]);
    git_in(&top, &["commit", "-q", "-m", "seed"]);
    write_file(&top, "main.c", shift_jis(new));
    std::fs::remove_file(top.join("gone.c")).unwrap();

    let changed = read(&top, "main.c", &head()).await;
    let gone = read(&top, "gone.c", &head()).await;

    assert_eq!(
        texts(&changed),
        [
            "// 初期化する",
            "// 設定を読み込む",
            "int x = 0;",
            "// 表示"
        ]
    );
    assert_eq!(texts(&gone), ["// 初期化する", "int x = 0;", "// 表示"]);
}

async fn opening(top: &Path, path: &str) -> FileOpening {
    file_opening(&git_for_tests(), top, path, DrawnImages::Elsewhere).await
}

#[tokio::test]
async fn a_heic_on_this_host_is_an_image_for_an_app_on_a_mac_alone() {
    let (_scratch, top) = repository();
    let heic = b"\0\0\0\x18ftypheic";
    write_file(&top, "photo.heic", heic);
    let git = git_for_tests();

    for (drawn, expected) in [
        (
            DrawnImages::OnMacOs,
            FileOpening::Image {
                path: "photo.heic".to_owned(),
            },
        ),
        (DrawnImages::Elsewhere, FileOpening::Refused),
    ] {
        let opening = file_opening(&git, &top, "photo.heic", drawn).await;
        let read = read_file(&git, &top, "photo.heic", &head(), drawn, None).await;

        assert_eq!(opening, expected);
        let is_image = matches!(read.content, FileContent::Image { .. });
        assert_eq!(is_image, drawn == DrawnImages::OnMacOs);
    }
}

fn as_text(path: &str) -> FileOpening {
    FileOpening::Text {
        path: path.to_owned(),
    }
}

#[tokio::test]
async fn a_file_a_sparse_checkout_leaves_off_disk_does_not_open_and_one_deleted_beside_it_does() {
    let (_scratch, top) = repository();
    let files = [("far/a.txt", "a\n"), ("near/b.txt", "b\n")];
    commit_files(&top, &files, "seed");
    git_in(&top, &["sparse-checkout", "set", "near"]);
    std::fs::remove_file(top.join("near/b.txt")).unwrap();

    assert_eq!(opening(&top, "far/a.txt").await, FileOpening::Refused);
    assert_eq!(opening(&top, "near/b.txt").await, as_text("near/b.txt"));
}

#[tokio::test]
async fn a_file_added_to_the_index_then_deleted_opens_from_the_indexs_copy() {
    let (_scratch, top) = repository();
    write_file(&top, "new.txt", b"new\n");
    write_file(&top, "new.png", PNG);
    write_file(&top, "new.bin", b"\0\x01");
    git_in(&top, &["add", "."]);
    for path in ["new.txt", "new.png", "new.bin"] {
        std::fs::remove_file(top.join(path)).unwrap();
    }

    assert_eq!(opening(&top, "new.txt").await, as_text("new.txt"));
    let image = FileOpening::Image {
        path: "new.png".to_owned(),
    };
    assert_eq!(opening(&top, "new.png").await, image);
    assert_eq!(opening(&top, "new.bin").await, FileOpening::Refused);
}

#[tokio::test]
async fn a_gone_file_is_judged_by_the_indexs_copy_before_heads() {
    let (_scratch, top) = repository();
    commit_files(
        &top,
        &[("1:notes", "text\n"), ("unstaged", "text\n")],
        "seed",
    );
    write_file(&top, "1:notes", b"\0\x01");
    git_in(&top, &["add", "."]);
    git_in(&top, &["rm", "-q", "--cached", "unstaged"]);
    for path in ["1:notes", "unstaged"] {
        std::fs::remove_file(top.join(path)).unwrap();
    }

    assert_eq!(opening(&top, "1:notes").await, FileOpening::Refused);
    assert_eq!(opening(&top, "unstaged").await, as_text("unstaged"));
}

#[tokio::test]
async fn a_gone_file_past_the_text_cap_opens_to_say_it_is_too_large() {
    let (_scratch, top) = repository();
    let large = "a".repeat(TEXT_SIZE_LIMIT as usize + 1);
    commit_files(&top, &[("large", large.as_str())], "large");
    std::fs::remove_file(top.join("large")).unwrap();

    assert_eq!(opening(&top, "large").await, as_text("large"));
    let bytes = TEXT_SIZE_LIMIT + 1;
    assert_eq!(
        read(&top, "large", &head()).await.content,
        FileContent::TooLarge { bytes }
    );
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfirst\0";

async fn change(top: &Path, path: &str, order: &FileReadOrder) -> Option<ChangeKind> {
    read(top, path, order).await.change
}

#[tokio::test]
async fn a_file_with_no_rows_to_tell_says_what_git_says_of_its_change() {
    let large = vec![b'a'; TEXT_SIZE_LIMIT as usize + 1];
    for (path, committed, edited) in [
        ("logo.png", PNG, &b"\x89PNG\r\n\x1a\nsecond\0"[..]),
        ("blob.bin", b"\0\x01", b"\0\x02"),
        ("big.txt", &large, &[large.as_slice(), b"b"].concat()),
        ("filled.txt", b"", b"text\n"),
        ("emptied.txt", b"text\n", b""),
    ] {
        let (_scratch, top) = repository();
        write_file(&top, path, committed);
        assert_eq!(
            change(&top, path, &head()).await,
            Some(ChangeKind::Added),
            "{path}"
        );
        git_in(&top, &["add", path]);
        git_in(&top, &["commit", "-q", "-m", "seed"]);
        assert_eq!(change(&top, path, &head()).await, None, "{path}");
        write_file(&top, path, edited);
        assert_eq!(
            change(&top, path, &head()).await,
            Some(ChangeKind::Modified),
            "{path}"
        );
        std::fs::remove_file(top.join(path)).unwrap();
        assert_eq!(
            change(&top, path, &head()).await,
            Some(ChangeKind::Deleted),
            "{path}"
        );
    }
}

#[tokio::test]
async fn an_empty_new_file_is_added_and_an_ignored_one_has_no_change() {
    let (_scratch, top) = repository();
    commit_files(&top, &[(".gitignore", "*.log\n")], "seed");
    write_file(&top, "new.txt", b"");
    write_file(&top, "new.log", b"");

    assert_eq!(
        change(&top, "new.txt", &head()).await,
        Some(ChangeKind::Added)
    );
    assert_eq!(change(&top, "new.log", &head()).await, None);
}

#[tokio::test]
async fn a_file_the_disk_refuses_still_says_it_changed() {
    let (_scratch, top) = repository();
    commit_files(&top, &[("a.txt", "one\n")], "seed");
    write_file(&top, "a.txt", b"one\ntwo\n");
    set_mode(&top.join("a.txt"), 0o000);

    let refused = read(&top, "a.txt", &head()).await;

    assert_eq!(refused.content, FileContent::Unreadable);
    assert_eq!(refused.change, Some(ChangeKind::Modified));
}

#[tokio::test]
async fn since_the_base_a_committed_image_is_still_the_branchs_change() {
    let (_scratch, top) = repository();
    commit_files(&top, &[("a.txt", "one\n")], "seed");
    git_in(&top, &["branch", "base"]);
    write_file(&top, "logo.png", PNG);
    git_in(&top, &["add", "logo.png"]);
    git_in(&top, &["commit", "-q", "-m", "logo"]);

    assert_eq!(change(&top, "logo.png", &head()).await, None);
    assert_eq!(
        change(&top, "logo.png", &since("base")).await,
        Some(ChangeKind::Added)
    );
}

#[tokio::test]
async fn rows_say_a_change_an_edit_a_mode_or_neither_made() {
    let (_scratch, top) = repository();
    commit_files(
        &top,
        &[
            ("a.txt", "one\n"),
            ("run.sh", "echo\n"),
            ("same.txt", "x\n"),
        ],
        "seed",
    );
    write_file(&top, "a.txt", b"one\ntwo\n");
    set_mode(&top.join("run.sh"), 0o755);

    assert_eq!(
        change(&top, "a.txt", &head()).await,
        Some(ChangeKind::Modified)
    );
    assert_eq!(
        change(&top, "run.sh", &head()).await,
        Some(ChangeKind::Modified)
    );
    assert_eq!(change(&top, "same.txt", &head()).await, None);
}

#[tokio::test]
async fn a_file_out_of_the_index_is_added_or_deleted_where_git_ignores_it() {
    let (_scratch, top) = repository();
    commit_files(
        &top,
        &[
            ("a.txt", "one\n"),
            ("b.log", "one\n"),
            (".gitignore", "*.log\n"),
        ],
        "seed",
    );
    git_in(&top, &["rm", "-q", "--cached", "a.txt", "b.log"]);

    assert_eq!(
        change(&top, "a.txt", &head()).await,
        Some(ChangeKind::Added)
    );
    assert_eq!(
        change(&top, "b.log", &head()).await,
        Some(ChangeKind::Deleted)
    );
}

#[tokio::test]
async fn a_file_in_an_embedded_repository_is_read_against_that_repositorys_head_under_any_scope() {
    let (_scratch, top) = repository();
    let embedded = top.join("libs/embedded");
    std::fs::create_dir_all(&embedded).unwrap();
    git_in(&embedded, &["init", "-q"]);
    commit_files(&embedded, &[("src/a.txt", "one\n")], "seed");
    write_file(&top, "libs/embedded/src/a.txt", b"one\ntwo\n");

    for order in [head(), since("main")] {
        let read = read(&top, "libs/embedded/src/a.txt", &order).await;
        assert_eq!(kinds(&read), [Context, Added]);
        assert_eq!(read.change, Some(ChangeKind::Modified));
    }
    commit_files(&embedded, &[("src/a.txt", "one\ntwo\n")], "second");
    let read = read(&top, "libs/embedded/src/a.txt", &head()).await;
    assert_eq!(kinds(&read), [Context, Context]);
}

#[tokio::test]
async fn reading_files_writes_nothing_under_dot_git() {
    let (_scratch, top) = repository();
    commit_files(
        &top,
        &[("a.txt", "one\n"), ("touched.txt", "one\n")],
        "files",
    );
    write_file(&top, "a.txt", b"two\n");
    write_file(&top, "touched.txt", b"one\n");
    let before = git_directory_files(&top);

    for order in [head(), since("refs/heads/main")] {
        for path in ["a.txt", "touched.txt"] {
            read(&top, path, &order).await;
        }
    }

    assert_eq!(git_directory_files(&top), before);
}
