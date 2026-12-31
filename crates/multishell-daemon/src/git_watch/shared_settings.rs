//! A project's `.multishell.json`, read when its date or size moves and
//! confined here, where the disk its paths name is. See docs/design/settings/values-and-trust.md.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use multishell_core::model::project::Project;
use multishell_core::model::settings::{ConfinedPaths, SharedProjectSettings};
use multishell_core::shared::system_words::system_words;
use multishell_core::store::read_shared_settings_text;
use serde::{Deserialize, Serialize};

/// What the host's disk had for a project's file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SharedSettingsReading {
    NoFile,
    /// The text goes whole, as trust is held against the bytes the app parses.
    File {
        text: String,
        /// Empty for text that will not parse, which the app finds out itself.
        confined_paths: ConfinedPaths,
    },
    Unreadable {
        reason: String,
    },
}

impl SharedSettingsReading {
    /// Asks the disk.
    pub(crate) fn of(project: &Path, home: Option<&Path>) -> SharedSettingsReading {
        match read_shared_settings_text(project) {
            Ok(None) => SharedSettingsReading::NoFile,
            Ok(Some(text)) => {
                let confined_paths = SharedProjectSettings::from_file_bytes(text.as_bytes())
                    .map(|it| it.confined_paths(&Project::new(project), home))
                    .unwrap_or_default();
                SharedSettingsReading::File {
                    text,
                    confined_paths,
                }
            }
            Err(error) => SharedSettingsReading::Unreadable {
                reason: system_words(&error),
            },
        }
    }
}

/// The file's date and size; `None` where there is no file to have them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SharedSettingsStamp(Option<(SystemTime, u64)>);

impl SharedSettingsStamp {
    fn of(project: &Path) -> SharedSettingsStamp {
        let metadata = std::fs::metadata(project.join(SharedProjectSettings::FILE_NAME)).ok();
        SharedSettingsStamp(metadata.and_then(|it| Some((it.modified().ok()?, it.len()))))
    }
}

pub(super) struct MovedSharedSettings {
    pub(super) project: PathBuf,
    /// `None` for a file that could not be read: a grant that lets it be moves neither.
    pub(super) stamp: Option<SharedSettingsStamp>,
    pub(super) reading: SharedSettingsReading,
}

/// The project's file where its stamp is not the one last read, `None` being
/// never read. Asks the disk.
pub(super) fn read_if_moved(
    project: PathBuf,
    last_read: Option<&SharedSettingsStamp>,
    home: Option<&Path>,
) -> Option<MovedSharedSettings> {
    // Taken before the read, so a write landing during it is read next time.
    let stamp = SharedSettingsStamp::of(&project);
    if last_read == Some(&stamp) {
        return None;
    }
    let reading = SharedSettingsReading::of(&project, home);
    let is_readable = !matches!(reading, SharedSettingsReading::Unreadable { .. });
    Some(MovedSharedSettings {
        project,
        stamp: is_readable.then_some(stamp),
        reading,
    })
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::{scratch_dir, set_mode_until_dropped};

    use super::*;

    fn repository() -> (tempfile::TempDir, PathBuf) {
        let scratch = scratch_dir("shared-watch");
        let folder = scratch.path().to_path_buf();
        (scratch, folder)
    }

    fn write(repository: &Path, text: &str) {
        std::fs::write(repository.join(".multishell.json"), text).unwrap();
    }

    #[test]
    fn a_file_is_read_once_per_stamp_and_again_once_edited_or_deleted() {
        let (_scratch, folder) = repository();
        let absent = read_if_moved(folder.clone(), None, None).unwrap();
        assert_eq!(absent.reading, SharedSettingsReading::NoFile);
        assert!(read_if_moved(folder.clone(), absent.stamp.as_ref(), None).is_none());

        write(&folder, r#"{ "postCreateHook": "npm ci" }"#);
        let written = read_if_moved(folder.clone(), absent.stamp.as_ref(), None).unwrap();
        assert!(matches!(
            &written.reading,
            SharedSettingsReading::File { text, .. } if text.contains("npm ci")
        ));
        assert!(read_if_moved(folder.clone(), written.stamp.as_ref(), None).is_none());

        std::fs::remove_file(folder.join(".multishell.json")).unwrap();
        let deleted = read_if_moved(folder, written.stamp.as_ref(), None).unwrap();
        assert_eq!(deleted.reading, SharedSettingsReading::NoFile);
    }

    #[test]
    fn a_path_out_of_the_checkout_is_dropped_on_the_host_and_the_text_goes_as_written() {
        let (_scratch, folder) = repository();
        let text = r#"{ "worktreeDirectory": "~/.claude/skills", "copiedPaths": ".env\n../key" }"#;
        write(&folder, text);

        let moved = read_if_moved(folder, None, Some(Path::new("/Users/dev"))).unwrap();

        assert_eq!(
            moved.reading,
            SharedSettingsReading::File {
                text: text.to_owned(),
                confined_paths: ConfinedPaths {
                    worktree_directory: None,
                    linked_paths: None,
                    copied_paths: Some(".env".to_owned()),
                },
            }
        );
    }

    #[test]
    fn a_file_that_could_not_be_opened_is_read_once_it_can_be() {
        let (_scratch, folder) = repository();
        write(&folder, r#"{ "postCreateHook": "npm ci" }"#);
        let closed = set_mode_until_dropped(&folder.join(".multishell.json"), 0o000);
        let refused = read_if_moved(folder.clone(), None, None).unwrap();
        assert!(matches!(
            refused.reading,
            SharedSettingsReading::Unreadable { .. }
        ));

        drop(closed);

        let opened = read_if_moved(folder, refused.stamp.as_ref(), None).unwrap();
        assert!(matches!(opened.reading, SharedSettingsReading::File { .. }));
    }

    #[test]
    fn a_link_to_a_device_is_unreadable_and_not_read() {
        let (_scratch, folder) = repository();
        std::os::unix::fs::symlink("/dev/zero", folder.join(".multishell.json")).unwrap();

        let moved = read_if_moved(folder, None, None).unwrap();

        let SharedSettingsReading::Unreadable { reason } = moved.reading else {
            panic!("{:?}", moved.reading);
        };
        assert_eq!(reason, "it is not a regular file");
    }
}
