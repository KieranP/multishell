//! A repository's `.multishell.json` on disk; see docs/design/settings/values-and-trust.md.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Read};
use std::path::Path;

use crate::file_write::write_atomically_creating_directory;
use crate::model::settings::SharedProjectSettings;
use crate::on_disk::says_nothing_is_there;

/// Far past any real file; a repository may commit one of any size.
const SIZE_LIMIT: u64 = 1024 * 1024;

/// The file at the repository's root as written, `None` where there is none.
/// Only a regular file is opened: a committed link may lead to a pipe or device.
pub fn read_shared_settings_text(repository: &Path) -> io::Result<Option<String>> {
    let path = repository.join(SharedProjectSettings::FILE_NAME);
    let metadata = match fs::metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if says_nothing_is_there(&error) => return Ok(None),
        Err(error) => return Err(error),
    };
    if !metadata.is_file() {
        return Err(io::Error::other("it is not a regular file"));
    }
    let file = match File::open(&path) {
        Ok(file) => file,
        Err(error) if says_nothing_is_there(&error) => return Ok(None),
        Err(error) => return Err(error),
    };
    // One byte past the cap tells a file over it from one at it.
    let mut bytes = Vec::new();
    file.take(SIZE_LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > SIZE_LIMIT {
        return Err(io::Error::new(
            ErrorKind::FileTooLarge,
            format!("it is over {SIZE_LIMIT} bytes"),
        ));
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| io::Error::new(ErrorKind::InvalidData, "it is not UTF-8 text"))
}

/// Whole or not at all. A link at its path is replaced, never written through,
/// as a repository may have committed one to a file of the user's.
pub fn write_shared_settings_text(repository: &Path, text: &str) -> io::Result<()> {
    // The write makes missing folders, which would bring back a project's.
    if !repository.is_dir() {
        return Err(io::Error::from(ErrorKind::NotFound));
    }
    write_atomically_creating_directory(
        &repository.join(SharedProjectSettings::FILE_NAME),
        text.as_bytes(),
    )
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    #[test]
    fn a_missing_file_reads_as_none_and_a_written_one_comes_back_byte_for_byte() {
        let root = scratch_dir("shared");
        assert_eq!(read_shared_settings_text(root.path()).unwrap(), None);

        let written = "{ \"branchPrefix\": \"team/\" }\r\n\n";
        fs::write(root.path().join(".multishell.json"), written).unwrap();

        assert_eq!(
            read_shared_settings_text(root.path()).unwrap().as_deref(),
            Some(written)
        );
    }

    #[test]
    fn a_folder_or_a_link_to_a_device_at_the_files_name_is_refused_without_being_read() {
        let root = scratch_dir("shared-odd");
        let file = root.path().join(".multishell.json");
        let refusal = || {
            read_shared_settings_text(root.path())
                .unwrap_err()
                .to_string()
        };
        fs::create_dir(&file).unwrap();
        assert_eq!(refusal(), "it is not a regular file");

        fs::remove_dir(&file).unwrap();
        symlink("/dev/zero", &file).unwrap();

        assert_eq!(refusal(), "it is not a regular file");
    }

    #[test]
    fn a_file_at_the_size_limit_reads_and_one_byte_more_is_refused() {
        let root = scratch_dir("shared-large");
        let file = root.path().join(".multishell.json");
        let limit = usize::try_from(SIZE_LIMIT).unwrap();

        fs::write(&file, " ".repeat(limit)).unwrap();
        let at_limit = read_shared_settings_text(root.path()).unwrap();
        fs::write(&file, " ".repeat(limit + 1)).unwrap();
        let over = read_shared_settings_text(root.path()).unwrap_err();

        assert_eq!(at_limit.map(|it| it.len()), Some(limit));
        assert_eq!(over.kind(), ErrorKind::FileTooLarge);
    }

    #[test]
    fn bytes_that_are_not_utf_8_are_refused_rather_than_replaced() {
        let root = scratch_dir("shared-bytes");
        fs::write(root.path().join(".multishell.json"), b"{ \"a\": \"\xff\" }").unwrap();

        let error = read_shared_settings_text(root.path()).unwrap_err();

        assert_eq!(error.kind(), ErrorKind::InvalidData);
    }

    #[test]
    fn a_link_to_nothing_reads_as_no_file() {
        let root = scratch_dir("shared-dangling");
        symlink(
            root.path().join("nowhere"),
            root.path().join(".multishell.json"),
        )
        .unwrap();

        assert_eq!(read_shared_settings_text(root.path()).unwrap(), None);
    }

    #[test]
    fn a_write_replaces_a_committed_link_and_never_makes_a_missing_repository() {
        let root = scratch_dir("shared-settings-write");
        let mine = root.path().join("mine.json");
        fs::write(&mine, "mine").unwrap();
        let repository = root.path().join("repo");
        assert!(write_shared_settings_text(&repository, "{}").is_err());
        assert!(!repository.exists());
        fs::create_dir(&repository).unwrap();
        symlink(&mine, repository.join(SharedProjectSettings::FILE_NAME)).unwrap();

        write_shared_settings_text(&repository, "{}").unwrap();

        assert_eq!(
            read_shared_settings_text(&repository).unwrap().as_deref(),
            Some("{}")
        );
        assert_eq!(fs::read_to_string(&mine).unwrap(), "mine");
    }
}
