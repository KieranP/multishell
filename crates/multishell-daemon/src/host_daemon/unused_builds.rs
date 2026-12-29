//! Builds an app copied to a host and no app has used for a month, taken
//! away by a newer build's daemon as it starts. See docs/design/remote-hosts.md.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::helper_socket::is_served_elsewhere;
use crate::other_builds::other_builds_beside;
use crate::state_paths::HELPER_NAME;

/// A month: an app updated since has long copied its own build.
pub(super) const UNUSED_FOR: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// Touched on each connect and hourly while a daemon runs, so a build in use
/// never looks a month old.
const LAST_USED_NAME: &str = "last-used";
pub(super) const IN_USE_TOUCH_EVERY: Duration = Duration::from_secs(60 * 60);

/// Marks the build folder used now.
pub(super) fn mark_used(build_folder: &Path) -> io::Result<()> {
    let marker = File::options()
        .create(true)
        .append(true)
        .open(build_folder.join(LAST_USED_NAME))?;
    marker.set_modified(SystemTime::now())
}

/// Removes the other builds last used before `now - unused_for`. Nothing where `build_folder` is no
/// installed build, so a daemon run from elsewhere spares its neighbours.
pub(super) fn remove_unused_builds(
    build_folder: &Path,
    now: SystemTime,
    unused_for: Duration,
) -> Vec<PathBuf> {
    let Some(cutoff) = now.checked_sub(unused_for) else {
        return Vec::new();
    };
    other_builds_beside(build_folder)
        .into_iter()
        .filter(|folder| last_used(folder).is_some_and(|used| used < cutoff))
        .filter(|folder| !has_running_daemon(folder))
        .filter(|folder| fs::remove_dir_all(folder).is_ok())
        .collect()
}

/// The marker's time. A build copied before markers has none, and its daemon's socket moves the
/// folder's own time as it comes and goes, as a start does the log's.
fn last_used(build_folder: &Path) -> Option<SystemTime> {
    let modified = |path: &Path| fs::metadata(path).ok()?.modified().ok();
    modified(&build_folder.join(LAST_USED_NAME)).or_else(|| {
        let log = modified(&build_folder.join(super::LOG_NAME));
        let build = modified(&build_folder.join(HELPER_NAME));
        modified(build_folder).max(log).max(build)
    })
}

pub(super) fn has_running_daemon(build_folder: &Path) -> bool {
    is_served_elsewhere(&super::daemon_socket_in(build_folder))
}

#[cfg(test)]
mod tests {
    use std::os::unix::net::UnixListener;
    #[cfg(target_os = "linux")]
    use std::os::unix::net::UnixStream;

    use multishell_test_support::scratch::{scratch_dir, short_scratch_dir};

    use super::*;
    use crate::helper_socket::ClaimHeldElsewhere;
    use crate::remote_host::INSTALL_FOLDER;

    const DAY: Duration = Duration::from_secs(24 * 60 * 60);

    fn build(install: &Path, id: &str, used_days_ago: u64, now: SystemTime) -> PathBuf {
        let folder = install.join(id);
        fs::create_dir_all(&folder).unwrap();
        File::create(folder.join(HELPER_NAME)).unwrap();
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

    #[test]
    fn a_build_unused_for_a_month_is_removed_and_the_running_recent_and_foreign_ones_stay() {
        let scratch = short_scratch_dir("builds");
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

    #[test]
    fn a_build_whose_daemon_answers_no_connect_stays_while_it_holds_its_claim() {
        let scratch = short_scratch_dir("builds");
        let install = scratch.path().join(INSTALL_FOLDER);
        let now = SystemTime::now();
        let own = build(&install, "000000000000000a", 0, now);
        let wedged = build(&install, "000000000000000b", 60, now);
        let Some(daemon) = ClaimHeldElsewhere::on(&wedged.join(super::super::SOCKET_NAME)) else {
            return;
        };

        assert!(remove_unused_builds(&own, now, UNUSED_FOR).is_empty());
        assert!(wedged.exists());

        drop(daemon);
        assert_eq!(remove_unused_builds(&own, now, UNUSED_FOR), [wedged]);
    }

    #[test]
    fn asking_whether_a_build_is_in_use_leaves_nothing_in_its_folder() {
        let scratch = short_scratch_dir("builds");
        let folder = build(scratch.path(), "000000000000000a", 60, SystemTime::now());
        let names = || fs::read_dir(&folder).unwrap().count();
        let before = names();

        assert!(!has_running_daemon(&folder));

        assert_eq!(names(), before);
    }

    #[test]
    fn a_build_copied_before_the_marker_was_last_used_as_its_daemon_last_started_or_ended() {
        let scratch = short_scratch_dir("builds");
        let install = scratch.path().join(INSTALL_FOLDER);
        let now = SystemTime::now();
        let own = build(&install, "000000000000000a", 0, now);
        let unmarked = |id: &str, folder_days: u32, log_days: Option<u32>| {
            let folder = build(&install, id, 0, now);
            fs::remove_file(folder.join(LAST_USED_NAME)).unwrap();
            let set = |path: &Path, days: u32| {
                File::open(path)
                    .unwrap()
                    .set_modified(now - DAY * days)
                    .unwrap();
            };
            set(&folder.join(HELPER_NAME), 90);
            if let Some(days) = log_days {
                let log = folder.join(super::super::LOG_NAME);
                File::create(&log).unwrap();
                set(&log, days);
            }
            set(&folder, folder_days);
            folder
        };
        let unused = unmarked("000000000000000b", 60, Some(61));
        let ended_lately = unmarked("000000000000000c", 3, Some(80));
        let started_lately = unmarked("000000000000000d", 60, Some(3));

        let removed = remove_unused_builds(&own, now, UNUSED_FOR);

        assert_eq!(removed, [unused]);
        assert!(ended_lately.exists() && started_lately.exists());
    }

    /// Linux makes a blocking connect wait out a full backlog; macOS refuses it.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_build_whose_daemon_has_a_full_backlog_stays_and_holds_up_no_start() {
        let scratch = short_scratch_dir("builds");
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
