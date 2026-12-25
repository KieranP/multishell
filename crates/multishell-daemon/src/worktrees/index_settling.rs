//! A new worktree's index, brought to where git trusts it; see
//! docs/design/worktrees/creating.md.

use std::ffi::OsStr;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use multishell_git::run;
use rustix::fs::{AtFlags, CWD, Timespec, Timestamps, UTIME_OMIT, utimensat};

use crate::blocking_work::on_blocking_thread;

/// Has git trust the stat data it keeps, so the first status read of the new
/// worktree does not rehash every file.
pub(super) async fn settle_index(git: &Path, folder: &Path) {
    if let Some((index, tracked)) = index_and_tracked_files(git, folder).await {
        let dating = move || date_before_index(&index, &tracked);
        let _shutting_down = on_blocking_thread(dating).await;
    }
    let _ = run(git, folder, &["update-index", "-q", "--refresh"]).await;
}

async fn index_and_tracked_files(git: &Path, folder: &Path) -> Option<(PathBuf, Vec<PathBuf>)> {
    let (index, listed) = tokio::join!(
        run(git, folder, &["rev-parse", "--git-path", "index"]),
        run(git, folder, &["ls-files", "-z"]),
    );
    let index = index.ok().filter(|output| output.succeeded())?;
    let listed = listed.ok().filter(|output| output.succeeded())?;
    let index = index.standard_output.strip_suffix(b"\n")?;
    let in_folder = |path| folder.join(OsStr::from_bytes(path));
    let tracked = listed.standard_output.split(|byte| *byte == 0);
    let tracked = tracked.filter(|path| !path.is_empty()).map(in_folder);
    Some((in_folder(index), tracked.collect()))
}

/// git reads a file again at each status while its date is not of a second
/// before its index's. A later edit still shows, its own date being another.
fn date_before_index(index: &Path, tracked: &[PathBuf]) {
    let Ok(index) = index.symlink_metadata() else {
        return;
    };
    for file in tracked {
        let is_untrusted = file
            .symlink_metadata()
            .is_ok_and(|file| !file.is_dir() && file.mtime() >= index.mtime());
        if is_untrusted {
            let _ = set_modified_second(file, index.mtime() - 1);
        }
    }
}

/// The date of a link itself, not of what it points at.
fn set_modified_second(file: &Path, second: i64) -> io::Result<()> {
    let times = Timestamps {
        last_access: Timespec {
            tv_sec: 0,
            tv_nsec: UTIME_OMIT,
        },
        last_modification: Timespec {
            tv_sec: second,
            tv_nsec: 0,
        },
    };
    Ok(utimensat(CWD, file, &times, AtFlags::SYMLINK_NOFOLLOW)?)
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::os::unix::fs::symlink;
    use std::time::{Duration, SystemTime};

    use multishell_git::test_repository::{
        commit_file, git_for_tests, git_in, repository, write_file,
    };
    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    const AN_HOUR: Duration = Duration::from_secs(3600);

    fn date(path: &Path, modified: SystemTime) {
        File::open(path).unwrap().set_modified(modified).unwrap();
    }

    fn second_of(path: &Path) -> i64 {
        path.symlink_metadata().unwrap().mtime()
    }

    #[tokio::test]
    async fn a_file_as_new_as_the_index_is_dated_before_it_and_an_older_one_left() {
        let (_scratch, top) = repository();
        commit_file(&top, "older.txt", "older");
        commit_file(&top, "newer.txt", "newer");
        let now = SystemTime::now();
        date(&top.join("older.txt"), now - AN_HOUR);
        date(&top.join("newer.txt"), now + AN_HOUR);
        let older = second_of(&top.join("older.txt"));

        settle_index(&git_for_tests(), &top).await;

        assert!(second_of(&top.join("newer.txt")) < second_of(&top.join(".git/index")));
        assert_eq!(second_of(&top.join("older.txt")), older);
        assert_eq!(git_in(&top, &["diff-files"]), "");
    }

    #[tokio::test]
    async fn an_edit_as_long_as_what_it_replaces_is_seen_right_after() {
        let (_scratch, top) = repository();
        commit_file(&top, "count.txt", "1");
        settle_index(&git_for_tests(), &top).await;

        write_file(&top, "count.txt", "2");

        assert_eq!(git_in(&top, &["diff", "--name-only"]).trim(), "count.txt");
    }

    #[tokio::test]
    async fn a_change_made_before_the_index_settles_stays_a_change() {
        let (_scratch, top) = repository();
        commit_file(&top, "count.txt", "1");
        write_file(&top, "count.txt", "2");

        settle_index(&git_for_tests(), &top).await;

        assert_eq!(git_in(&top, &["diff", "--name-only"]).trim(), "count.txt");
    }

    #[tokio::test]
    async fn a_link_is_dated_itself_and_what_it_points_at_is_left() {
        let (_scratch, top) = repository();
        let elsewhere = scratch_dir("elsewhere");
        let target = elsewhere.path().join("target.txt");
        std::fs::write(&target, "outside").unwrap();
        date(&target, SystemTime::now() + AN_HOUR);
        let dated = second_of(&target);
        symlink(&target, top.join("link")).unwrap();
        git_in(&top, &["add", "link"]);

        settle_index(&git_for_tests(), &top).await;

        assert!(second_of(&top.join("link")) < second_of(&top.join(".git/index")));
        assert_eq!(second_of(&target), dated);
    }
}
