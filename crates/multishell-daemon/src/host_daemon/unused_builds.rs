//! Builds an app copied to a host and no app has used for a month, taken
//! away by a newer build's daemon as it starts. See Docs/design/remote-hosts.md.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::helper_socket::is_listening;
use crate::remote_host::{INSTALL_FOLDER, is_build_id};

/// A month: an app updated since has long copied its own build.
pub(super) const UNUSED_FOR: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// Touched on each connect and hourly while a daemon runs, so a build in use
/// never looks a month old.
pub(super) const LAST_USED_NAME: &str = "last-used";
pub(super) const IN_USE_TOUCH_EVERY: Duration = Duration::from_secs(60 * 60);

/// Marks the build folder used now.
pub(super) fn mark_used(build_folder: &Path) -> io::Result<()> {
    let marker = File::options()
        .create(true)
        .append(true)
        .open(build_folder.join(LAST_USED_NAME))?;
    marker.set_modified(SystemTime::now())
}

/// The other builds beside `build_folder` last used before `now - unused_for`,
/// removed. Nothing where `build_folder` is not an installed build, so a
/// daemon run from elsewhere never touches its neighbours.
pub(super) fn remove_unused_builds(
    build_folder: &Path,
    now: SystemTime,
    unused_for: Duration,
) -> Vec<PathBuf> {
    let Some(install_folder) = build_folder
        .parent()
        .filter(|it| it.file_name().is_some_and(|name| name == INSTALL_FOLDER))
    else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(install_folder) else {
        return Vec::new();
    };
    let Some(cutoff) = now.checked_sub(unused_for) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|folder| folder.as_path() != build_folder)
        .filter(|folder| {
            folder
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(is_build_id)
        })
        .filter(|folder| last_used(folder).is_some_and(|used| used < cutoff))
        .filter(|folder| !has_daemon_listening(folder))
        .filter(|folder| fs::remove_dir_all(folder).is_ok())
        .collect()
}

/// The marker's time, else the build file's for one copied before markers.
fn last_used(build_folder: &Path) -> Option<SystemTime> {
    [LAST_USED_NAME, "multishell"]
        .into_iter()
        .find_map(|name| fs::metadata(build_folder.join(name)).ok()?.modified().ok())
}

fn has_daemon_listening(build_folder: &Path) -> bool {
    is_listening(&build_folder.join(super::SOCKET_NAME))
}

#[cfg(test)]
mod tests {
    use std::os::unix::net::UnixListener;
    #[cfg(target_os = "linux")]
    use std::os::unix::net::UnixStream;

    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    const DAY: Duration = Duration::from_secs(24 * 60 * 60);

    fn build(install: &Path, id: &str, used_days_ago: u64, now: SystemTime) -> PathBuf {
        let folder = install.join(id);
        fs::create_dir_all(&folder).unwrap();
        File::create(folder.join("multishell")).unwrap();
        mark_used(&folder).unwrap();
        let marker = File::options()
            .append(true)
            .open(folder.join(LAST_USED_NAME))
            .unwrap();
        marker
            .set_modified(now - DAY * used_days_ago as u32)
            .unwrap();
        folder
    }

    /// Short, as a socket path holds at most 104 bytes on macOS.
    fn short_scratch() -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix("ms-")
            .tempdir_in("/tmp")
            .unwrap()
    }

    #[test]
    fn a_build_unused_for_a_month_is_removed_and_the_running_recent_and_foreign_ones_stay() {
        let scratch = short_scratch();
        let install = scratch.path().join(INSTALL_FOLDER);
        let now = SystemTime::now();
        let own = build(&install, "000000000000000a", 90, now);
        let stale = build(&install, "000000000000000b", 31, now);
        let recent = build(&install, "000000000000000c", 3, now);
        let serving = build(&install, "000000000000000d", 60, now);
        let _listener = UnixListener::bind(serving.join(super::super::SOCKET_NAME)).unwrap();
        let foreign = build(&install, "notes", 400, now);

        let removed = remove_unused_builds(&own, now, UNUSED_FOR);

        assert_eq!(removed, std::slice::from_ref(&stale));
        assert!(!stale.exists());
        for kept in [own, recent, serving, foreign] {
            assert!(kept.exists(), "{} was removed", kept.display());
        }
    }

    /// Linux makes a blocking connect wait out a full backlog; macOS refuses it.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_build_whose_daemon_has_a_full_backlog_stays_and_holds_up_no_start() {
        let scratch = short_scratch();
        let install = scratch.path().join(INSTALL_FOLDER);
        let now = SystemTime::now();
        let own = build(&install, "000000000000000a", 0, now);
        let wedged = build(&install, "000000000000000b", 60, now);
        let socket = wedged.join(super::super::SOCKET_NAME);
        let listener = UnixListener::bind(&socket).unwrap();
        rustix::net::listen(&listener, 0).unwrap();
        let _queued = UnixStream::connect(&socket).unwrap();
        let (finished, removal) = std::sync::mpsc::channel();

        std::thread::spawn(move || {
            let _ = finished.send(remove_unused_builds(&own, now, UNUSED_FOR));
        });

        let removed = removal.recv_timeout(Duration::from_secs(10));
        assert_eq!(removed, Ok(Vec::new()));
        assert!(wedged.exists());
    }

    #[test]
    fn a_daemon_run_from_outside_the_install_folder_removes_nothing() {
        let scratch = scratch_dir("builds");
        let now = SystemTime::now();
        let own = build(scratch.path(), "000000000000000a", 0, now);
        let neighbour = build(scratch.path(), "000000000000000b", 90, now);

        assert!(remove_unused_builds(&own, now, UNUSED_FOR).is_empty());
        assert!(neighbour.exists());
    }
}
