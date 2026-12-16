//! A host's drops directory: files made for a program in a pane to read, a
//! directory each, swept a week on. See Docs/design/terminals/paste-and-drop.md.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use std::{fs, io};

use uuid::Uuid;

use crate::process_log::log_error;
use crate::protocol::{ReplyBody, RequestFailure};

const RETENTION: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// A new directory in `drops`, dated now, so two files of a name never collide.
pub fn make_directory(drops: &Path) -> io::Result<PathBuf> {
    let directory = drops.join(Uuid::new_v4().to_string());
    fs::create_dir_all(&directory)?;
    Ok(directory)
}

/// Dates `directory` now, so it is kept for another week.
pub fn keep(directory: &Path) -> io::Result<()> {
    fs::File::open(directory)?.set_modified(SystemTime::now())
}

/// A file called `name` holding `text`, in a directory of its own, for an
/// agent to read.
pub fn write_note(drops: &Path, name: &str, text: &str) -> io::Result<PathBuf> {
    let directory = make_directory(drops)?;
    let file = directory.join(name);
    if let Err(error) = fs::write(&file, text).and_then(|()| keep(&directory)) {
        let _unswept = fs::remove_dir_all(&directory);
        return Err(error);
    }
    Ok(file)
}

/// Takes back a note no agent was told of, with the directory it alone holds.
pub fn discard_note(file: &Path) -> io::Result<()> {
    file.parent().map_or(Ok(()), fs::remove_dir_all)
}

/// Removes what is dated over a week before `now`. A link goes as itself, by
/// its own date, and what it names is left alone.
pub fn sweep(drops: &Path, now: SystemTime) -> io::Result<()> {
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

/// The note an app on another machine asked for. A host's daemon may never be
/// relaunched, so it sweeps as it writes.
pub(crate) async fn answer_write_note(
    drops: Option<PathBuf>,
    name: String,
    text: String,
) -> Result<ReplyBody, RequestFailure> {
    let Some(drops) = drops else {
        return Err(RequestFailure::Unanswerable);
    };
    let written = tokio::task::spawn_blocking(move || {
        if let Err(error) = sweep(&drops, SystemTime::now()) {
            log_error("sweeping the drops directory", &error);
        }
        write_note(&drops, &name, &text)
    })
    .await;
    match written {
        Ok(Ok(file)) => Ok(ReplyBody::NoteWritten { file }),
        Ok(Err(error)) => Err(RequestFailure::FileNotWritten(error.to_string())),
        Err(error) => Err(RequestFailure::LaunchFailed(error.to_string())),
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

    #[test]
    fn two_notes_of_a_name_are_files_of_their_own_and_one_discarded_leaves_the_other() {
        let drops = scratch_dir("drops");

        let first = write_note(drops.path(), "review-main.md", "one\n").unwrap();
        let second = write_note(drops.path(), "review-main.md", "two\n").unwrap();
        discard_note(&first).unwrap();

        assert!(!first.parent().unwrap().exists());
        assert!(second.ends_with("review-main.md"));
        assert_eq!(fs::read_to_string(second).unwrap(), "two\n");
    }

    #[test]
    fn a_note_that_cannot_be_written_leaves_no_directory() {
        let drops = scratch_dir("drops");

        assert!(write_note(drops.path(), &"n".repeat(400), "one").is_err());

        assert_eq!(fs::read_dir(drops.path()).unwrap().count(), 0);
    }
}
