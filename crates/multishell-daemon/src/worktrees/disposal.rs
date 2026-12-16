//! A removed worktree's directory, moved to the Trash where the settings say
//! and the volume has one, else deleted outright.

use std::io;
use std::path::Path;

#[cfg(target_os = "linux")]
mod freedesktop_trash;

/// Why a directory is still there.
#[derive(Debug)]
pub(crate) enum NotDisposed {
    Refused(io::Error),
    /// The deletion reported success and took nothing.
    StillThere,
}

/// Where the directory goes, by the trash-removed-worktrees setting.
pub(crate) async fn dispose_of(folder: &Path, moves_to_trash: bool) -> Result<(), NotDisposed> {
    let folder = folder.to_path_buf();
    tokio::task::spawn_blocking(move || {
        // A volume with no Trash, or one refusing the move, deletes outright.
        if moves_to_trash && move_to_trash(&folder).is_ok() && !exists(&folder) {
            return Ok(());
        }
        match std::fs::remove_dir_all(&folder) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                Err(NotDisposed::Refused(error))
            }
            _ if exists(&folder) => Err(NotDisposed::StillThere),
            _ => Ok(()),
        }
    })
    .await
    .map_err(|error| NotDisposed::Refused(io::Error::other(error)))?
}

fn exists(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

#[cfg(target_os = "macos")]
fn move_to_trash(path: &Path) -> io::Result<()> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};

    let text = path
        .to_str()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(text));
    let manager = NSFileManager::defaultManager();
    manager
        .trashItemAtURL_resultingItemURL_error(&url, None)
        .map_err(|error| io::Error::other(error.localizedDescription().to_string()))
}

#[cfg(target_os = "linux")]
fn move_to_trash(path: &Path) -> io::Result<()> {
    freedesktop_trash::move_to_home_trash(path)
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    #[tokio::test]
    async fn with_the_trash_off_the_directory_and_everything_in_it_is_deleted() {
        let scratch = scratch_dir("disposal");
        let folder = scratch.path().join("feat");
        std::fs::create_dir_all(folder.join("src")).unwrap();
        std::fs::write(folder.join("src/main.rs"), "fn main() {}").unwrap();

        dispose_of(&folder, false).await.unwrap();

        assert!(!folder.exists());
    }

    #[tokio::test]
    async fn a_directory_already_gone_is_disposed_of() {
        let scratch = scratch_dir("disposal");
        assert!(
            dispose_of(&scratch.path().join("gone"), false)
                .await
                .is_ok()
        );
    }
}
