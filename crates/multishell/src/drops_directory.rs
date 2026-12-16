//! Files made for a pane to be typed the path of, a directory each, which
//! launch sweeps a week on. See Docs/design/terminals/paste-and-drop.md.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use std::{fs, io};

use gpui::{App, Global};
use uuid::Uuid;

use crate::app::{log_error, state_paths};

const RETENTION: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// Unset in a test that names no scratch one, which then saves nothing.
pub(crate) struct DropsDirectory(pub(crate) PathBuf);

impl Global for DropsDirectory {}

pub(crate) fn start(cx: &mut App) {
    let Some(paths) = state_paths() else {
        return;
    };
    let drops = paths.drops_directory();
    cx.set_global(DropsDirectory(drops.clone()));
    cx.background_executor()
        .spawn(async move {
            if let Err(error) = sweep(&drops, SystemTime::now()) {
                log_error("sweeping the drops directory", &error);
            }
        })
        .detach();
}

/// A new directory in `drops`, dated now, so two files of a name never collide.
pub(crate) fn make_directory(drops: &Path) -> io::Result<PathBuf> {
    let directory = drops.join(Uuid::new_v4().to_string());
    fs::create_dir_all(&directory)?;
    Ok(directory)
}

/// Dates `directory` now, so it is kept for another week.
pub(crate) fn keep(directory: &Path) -> io::Result<()> {
    fs::File::open(directory)?.set_modified(SystemTime::now())
}

/// Removes what is dated over a week before `now`. A link goes as itself, by
/// its own date, and what it names is left alone.
fn sweep(drops: &Path, now: SystemTime) -> io::Result<()> {
    let is_directory = match fs::symlink_metadata(drops) {
        Ok(metadata) => metadata.is_dir(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err(error),
    };
    if !is_directory {
        return Ok(());
    }
    let mut outcome = Ok(());
    for entry in fs::read_dir(drops)? {
        if let Err(error) = entry.and_then(|entry| remove_if_old(&entry, now)) {
            outcome = Err(error);
        }
    }
    outcome
}

fn remove_if_old(entry: &fs::DirEntry, now: SystemTime) -> io::Result<()> {
    let metadata = entry.metadata()?;
    let is_hidden = entry.file_name().as_encoded_bytes().starts_with(b".");
    let is_old = now
        .duration_since(metadata.modified()?)
        .is_ok_and(|age| age > RETENTION);
    if is_hidden || !is_old {
        Ok(())
    } else if metadata.is_dir() {
        fs::remove_dir_all(entry.path())
    } else {
        fs::remove_file(entry.path())
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    const DAY: Duration = Duration::from_secs(24 * 60 * 60);

    fn directory_dated(modified: SystemTime, drops: &Path) -> PathBuf {
        let directory = make_directory(drops).unwrap();
        fs::write(directory.join("shot.png"), "").unwrap();
        fs::File::open(&directory)
            .unwrap()
            .set_modified(modified)
            .unwrap();
        directory
    }

    #[test]
    fn the_first_directory_makes_the_drops_directory_and_each_is_its_own() {
        let scratch = scratch_dir("drops");
        let drops = scratch.path().join("state/drops");

        let first = make_directory(&drops).unwrap();
        let second = make_directory(&drops).unwrap();

        assert_ne!(first, second);
        assert!(first.is_dir() && second.is_dir());
        assert_eq!(first.parent(), Some(drops.as_path()));
    }

    #[test]
    fn a_sweep_takes_what_is_over_a_week_old_and_leaves_the_rest() {
        let drops = scratch_dir("drops");
        let now = SystemTime::now();
        let old = directory_dated(now - DAY * 8, drops.path());
        let recent = directory_dated(now - DAY * 6, drops.path());

        sweep(drops.path(), now).unwrap();

        assert!(!old.exists());
        assert!(recent.join("shot.png").exists());
    }

    #[test]
    fn a_kept_directory_is_swept_a_week_after_it_was_kept() {
        let drops = scratch_dir("drops");
        let now = SystemTime::now();
        let directory = directory_dated(now - DAY * 8, drops.path());

        keep(&directory).unwrap();

        sweep(drops.path(), now + DAY * 6).unwrap();
        assert!(directory.exists());
        sweep(drops.path(), now + DAY * 8).unwrap();
        assert!(!directory.exists());
    }

    #[test]
    fn a_sweep_removes_links_and_leaves_what_they_name() {
        let scratch = scratch_dir("drops");
        let drops = scratch.path().join("drops");
        let outside = scratch.path().join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("kept.txt"), "kept").unwrap();
        let old = make_directory(&drops).unwrap();
        symlink(&outside, old.join("inside")).unwrap();
        symlink(&outside, drops.join("folder")).unwrap();
        symlink(outside.join("kept.txt"), drops.join("file")).unwrap();

        sweep(&drops, SystemTime::now() + DAY * 8).unwrap();

        assert_eq!(fs::read_dir(&drops).unwrap().count(), 0);
        assert_eq!(
            fs::read_to_string(outside.join("kept.txt")).unwrap(),
            "kept"
        );
    }

    #[test]
    fn a_drops_directory_that_is_itself_a_link_is_not_swept() {
        let scratch = scratch_dir("drops");
        let outside = scratch.path().join("outside");
        let old = make_directory(&outside).unwrap();
        let drops = scratch.path().join("drops");
        symlink(&outside, &drops).unwrap();

        sweep(&drops, SystemTime::now() + DAY * 8).unwrap();

        assert!(old.exists());
    }

    #[test]
    fn a_sweep_before_anything_was_saved_makes_nothing() {
        let scratch = scratch_dir("drops");
        let drops = scratch.path().join("drops");

        sweep(&drops, SystemTime::now()).unwrap();

        assert!(!drops.exists());
    }
}
