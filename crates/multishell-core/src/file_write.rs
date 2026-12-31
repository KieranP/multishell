//! A write that lands whole or not at all.

use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::{Duration, SystemTime};

use rustix::io::Errno;
use tempfile::NamedTempFile;

/// What `open` is asked for, less the umask, as a plain write makes it; a
/// temporary file's own 0600 would hide it from others.
const CREATED_FILE_MODE: u32 = 0o666;
/// Until the copy takes its source's mode.
const COPY_IN_PROGRESS_MODE: u32 = 0o600;
const TEMPORARY_PREFIX: &str = ".multishell-write-";
/// Past any write's length; what is older was left by a process that ended in the middle of one.
const LONGEST_WRITE: Duration = Duration::from_secs(60);

/// Whether `file` is what another process is writing one here to, and will rename.
pub fn is_write_under_way(file: &Path) -> bool {
    let is_temporary = file.file_name().is_some_and(|name| {
        name.as_encoded_bytes()
            .starts_with(TEMPORARY_PREFIX.as_bytes())
    });
    let modified = || fs::symlink_metadata(file).and_then(|it| it.modified());
    // A file written this instant can be stamped a hair ahead of the clock read after it.
    let from_now = |at: SystemTime| at.elapsed().unwrap_or_else(|ahead| ahead.duration());
    is_temporary && modified().is_ok_and(|at| from_now(at) < LONGEST_WRITE)
}

/// Writes the whole file or nothing, making its folder first. A link at `path` is replaced:
/// a caller writing the user's own file passes `on_disk::link_target` to write through it.
pub fn write_atomically_creating_directory(path: &Path, bytes: &[u8]) -> io::Result<()> {
    sync_and_persist(written_beside(path, bytes)?, path)
}

/// `write_atomically_creating_directory` for a file its writer checks and makes again at each
/// start: a power cut may leave it short, and it spares the disk a flush.
pub fn write_atomically_unsynced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    persist(written_beside(path, bytes)?, path)
}

/// `bytes` in a temporary file ready to take `path`'s place.
fn written_beside(path: &Path, bytes: &[u8]) -> io::Result<NamedTempFile> {
    let directory = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(directory)?;
    let mut temporary = temporary_file_in(directory, CREATED_FILE_MODE)?;
    // The rename would give the file the temporary's mode; one made private stays so.
    if let Ok(existing) = fs::metadata(path) {
        temporary
            .as_file()
            .set_permissions(existing.permissions())?;
    }
    temporary.as_file_mut().write_all(bytes)?;
    Ok(temporary)
}

/// `source`'s bytes under its mode, whole or not at all. A link at `destination` is replaced.
pub fn copy_atomically(source: &Path, destination: &Path) -> io::Result<()> {
    let source = File::open(source)?;
    let permissions = source.metadata()?.permissions();
    write_atomically_from(source, permissions, destination)
}

fn write_atomically_from(
    mut contents: impl Read,
    permissions: Permissions,
    destination: &Path,
) -> io::Result<()> {
    let directory = destination.parent().unwrap_or(Path::new("."));
    let mut temporary = temporary_file_in(directory, COPY_IN_PROGRESS_MODE)?;
    temporary.as_file().set_permissions(permissions)?;
    io::copy(&mut contents, temporary.as_file_mut())?;
    sync_and_persist(temporary, destination)
}

/// Synced first, or a power cut could leave the name on a file whose bytes were never written.
fn sync_and_persist(temporary: NamedTempFile, destination: &Path) -> io::Result<()> {
    flush(temporary.as_file())?;
    persist(temporary, destination)
}

/// On a Mac std asks the drive to empty its own cache too, which a network share may refuse.
fn flush(file: &File) -> io::Result<()> {
    let refusals = [Errno::NOTSUP, Errno::NOTTY, Errno::NODEV, Errno::INVAL];
    let is_refusal =
        |it: &io::Error| Errno::from_io_error(it).is_some_and(|it| refusals.contains(&it));
    match file.sync_all() {
        Err(error) if is_refusal(&error) => Ok(rustix::fs::fsync(file)?),
        flushed => flushed,
    }
}

fn persist(temporary: NamedTempFile, destination: &Path) -> io::Result<()> {
    temporary
        .persist(destination)
        .map_err(|error| error.error)?;
    Ok(())
}

/// Opened here and written through its file: tempfile's own open and writes put the temporary's
/// path in a refusal's words.
fn temporary_file_in(directory: &Path, mode: u32) -> io::Result<NamedTempFile> {
    tempfile::Builder::new()
        .prefix(TEMPORARY_PREFIX)
        .make_in(directory, |path| {
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(mode)
                .open(path)
        })
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};

    use multishell_test_support::scratch::{scratch_dir, set_mode};

    use super::*;
    use crate::shared::system_words::system_sentence;

    #[cfg(target_os = "macos")]
    #[test]
    fn a_file_whose_volume_refuses_a_full_flush_is_flushed_as_it_can_be() {
        let refusing = File::open("/dev/null").unwrap();
        assert!(refusing.sync_all().is_err());

        flush(&refusing).unwrap();
    }

    #[test]
    fn a_write_makes_its_folder_and_leaves_nothing_else_beside_the_file() {
        let root = scratch_dir("atomic-write");
        let file = root.path().join("a/b/file.json");

        write_atomically_creating_directory(&file, b"{}").unwrap();

        assert_eq!(fs::read(&file).unwrap(), b"{}");
        assert_eq!(fs::read_dir(root.path().join("a/b")).unwrap().count(), 1);
    }

    #[test]
    fn a_write_whose_time_is_just_ahead_of_the_clock_is_under_way_and_one_far_ahead_is_not() {
        let root = scratch_dir("atomic-write-ahead");
        let file = root.path().join(".multishell-write-now");
        let is_under_way_at = |ahead: Duration| {
            let written = File::create(&file).unwrap();
            written.set_modified(SystemTime::now() + ahead).unwrap();
            is_write_under_way(&file)
        };

        assert!(is_under_way_at(Duration::from_secs(5)));
        assert!(!is_under_way_at(LONGEST_WRITE * 2));
    }

    struct CutShort;

    impl Read for CutShort {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::ErrorKind::StorageFull.into())
        }
    }

    #[test]
    fn a_copy_cut_short_leaves_nothing_at_its_name_or_beside_it() {
        let root = scratch_dir("atomic-copy");
        let contents = b"the first half".chain(CutShort);
        let mode = Permissions::from_mode(0o600);

        let failed = write_atomically_from(contents, mode, &root.path().join("copy.json"));

        assert_eq!(failed.unwrap_err().kind(), io::ErrorKind::StorageFull);
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_refusal_is_the_systems_plain_words_with_no_temporary_path() {
        let root = scratch_dir("atomic-refused");
        let source = root.path().join("settings.json");
        fs::write(&source, "{}").unwrap();

        let refused = copy_atomically(&source, &root.path().join("missing/copy.json"));

        let words = system_sentence(&refused.unwrap_err());
        assert_eq!(words, "No such file or directory.");
    }

    #[test]
    fn a_copy_keeps_the_files_mode_and_leaves_nothing_else_beside_it() {
        let root = scratch_dir("atomic-copy");
        let source = root.path().join("settings.json");
        fs::write(&source, "{}").unwrap();
        set_mode(&source, 0o600);
        let copied_to = root.path().join("copy.json");

        copy_atomically(&source, &copied_to).unwrap();

        assert_eq!(fs::read_to_string(&copied_to).unwrap(), "{}");
        let mode = fs::metadata(&copied_to).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
    }

    #[test]
    fn a_link_at_the_path_is_replaced_and_what_it_led_to_is_untouched() {
        let root = scratch_dir("atomic-write-link");
        let mine = root.path().join("mine.json");
        fs::write(&mine, "mine").unwrap();
        let link = root.path().join("link.json");
        symlink(&mine, &link).unwrap();

        write_atomically_creating_directory(&link, b"new").unwrap();

        assert_eq!(fs::read_to_string(&mine).unwrap(), "mine");
        assert!(
            !fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read_to_string(&link).unwrap(), "new");
    }
}
