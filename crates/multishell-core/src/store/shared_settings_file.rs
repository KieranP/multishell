//! A repository's `.multishell.json` on disk; see Docs/design/settings.md.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use super::ReadFailure;
use crate::model::settings::SharedProjectSettings;

/// The file at the repository's root as written, `None` where there is none.
/// One that is there but will not read fails, costing the file and not the project.
pub fn read_shared_settings(
    repository: &Path,
) -> Result<Option<SharedProjectSettings>, ReadFailure> {
    match fs::read(repository.join(SharedProjectSettings::FILE_NAME)) {
        Ok(bytes) => Ok(Some(SharedProjectSettings::from_file_bytes(&bytes)?)),
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            Ok(None)
        }
        Err(error) => Err(error.into()),
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use multishell_test_support::scratch::scratch_dir;

    use super::*;
    use crate::shared::hex_digest::sha256_hex;

    #[test]
    fn a_missing_file_reads_as_none_and_a_written_one_carries_the_digest_of_its_bytes() {
        let root = scratch_dir("shared");
        assert!(read_shared_settings(root.path()).unwrap().is_none());

        let file = root.path().join(".multishell.json");
        fs::write(&file, r#"{ "branchPrefix": "team/" }"#).unwrap();
        let read = read_shared_settings(root.path()).unwrap().unwrap();

        assert_eq!(read.branch_prefix.as_deref(), Some("team/"));
        assert_eq!(
            read.digest(),
            Some(sha256_hex(&fs::read(&file).unwrap()).as_str())
        );
    }

    #[test]
    fn a_file_that_is_not_json_fails_as_undecodable() {
        let root = scratch_dir("shared-broken");
        fs::write(root.path().join(".multishell.json"), "not json").unwrap();

        assert!(matches!(
            read_shared_settings(root.path()),
            Err(ReadFailure::Decode(_))
        ));
    }

    #[test]
    fn a_folder_at_the_files_name_fails_as_unreadable() {
        let root = scratch_dir("shared-folder");
        fs::create_dir(root.path().join(".multishell.json")).unwrap();

        assert!(matches!(
            read_shared_settings(root.path()),
            Err(ReadFailure::Read(_))
        ));
    }

    #[test]
    fn a_link_to_nothing_reads_as_no_file() {
        let root = scratch_dir("shared-dangling");
        symlink(
            root.path().join("nowhere"),
            root.path().join(".multishell.json"),
        )
        .unwrap();

        assert!(read_shared_settings(root.path()).unwrap().is_none());
    }
}
