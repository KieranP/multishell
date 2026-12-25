//! A removed worktree's directory, moved to the Trash where the settings say
//! and the volume has one, else deleted outright.

use std::io;
use std::path::Path;

use multishell_core::on_disk::is_entry_known_absent;
use multishell_core::process_log::log_error;

use crate::blocking_work::on_blocking_thread;

#[cfg(target_os = "linux")]
mod freedesktop_trash;

/// Why a directory is still there.
#[derive(Debug)]
pub(crate) enum NotDisposed {
    Refused(io::Error),
    /// The Trash or the deletion reported success and took nothing.
    StillThere,
}

type MoveToTrash = fn(&Path) -> io::Result<()>;

/// Where the directory goes, by the trash-removed-worktrees setting.
pub(crate) async fn dispose_of(folder: &Path, moves_to_trash: bool) -> Result<(), NotDisposed> {
    let mover: Option<MoveToTrash> = moves_to_trash.then_some(move_to_trash);
    dispose_through(folder, mover).await
}

async fn dispose_through(folder: &Path, mover: Option<MoveToTrash>) -> Result<(), NotDisposed> {
    let folder = folder.to_path_buf();
    on_blocking_thread(move || {
        // A volume with no Trash, or one refusing the move, deletes outright.
        match mover.map(|it| it(&folder)) {
            Some(Ok(())) if is_entry_known_absent(&folder) => return Ok(()),
            Some(Ok(())) => return Err(NotDisposed::StillThere),
            Some(Err(error)) => {
                log_error(&format!("moving {} to the Trash", folder.display()), &error);
            }
            None => {}
        }
        match remove_checkout(&folder) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                Err(NotDisposed::Refused(error))
            }
            _ if !is_entry_known_absent(&folder) => Err(NotDisposed::StillThere),
            _ => Ok(()),
        }
    })
    .await
    .map_err(|lost| NotDisposed::Refused(lost.into()))?
}

/// `.git` goes last: without it, what a refused deletion leaves reads as another
/// directory in the worktree's place, which a second removal passes over.
fn remove_checkout(folder: &Path) -> io::Result<()> {
    if folder.symlink_metadata()?.is_dir() {
        let entries = std::fs::read_dir(folder)?.collect::<io::Result<Vec<_>>>()?;
        for entry in entries.iter().filter(|entry| entry.file_name() != ".git") {
            let removed = match entry.file_type()?.is_dir() {
                true => std::fs::remove_dir_all(entry.path()),
                false => std::fs::remove_file(entry.path()),
            };
            if let Err(error) = removed
                && error.kind() != io::ErrorKind::NotFound
            {
                return Err(error);
            }
        }
    }
    std::fs::remove_dir_all(folder)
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
    use std::time::SystemTime;

    use multishell_core::process_log::lines_logged_since;
    use multishell_test_support::scratch::{scratch_dir, set_mode_until_dropped};

    use super::*;

    #[tokio::test]
    async fn a_directory_the_trash_refused_is_deleted_and_the_refusal_logged() {
        let scratch = scratch_dir("disposal");
        let folder = scratch.path().join("feat");
        std::fs::create_dir(&folder).unwrap();
        let before = SystemTime::now();

        dispose_through(&folder, Some(|_| Err(io::Error::other("no Trash here"))))
            .await
            .unwrap();

        assert!(!folder.exists());
        let refusal = format!("moving {} to the Trash: no Trash here", folder.display());
        let logged = lines_logged_since(before);
        assert!(logged.iter().any(|it| it.text == refusal), "{logged:?}");
    }

    #[tokio::test]
    async fn a_directory_the_trash_says_it_took_and_left_is_kept_and_still_there() {
        let scratch = scratch_dir("disposal");
        let folder = scratch.path().join("feat");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("unsaved.txt"), "work").unwrap();

        let disposed = dispose_through(&folder, Some(|_| Ok(()))).await;

        let kept = std::fs::read(folder.join("unsaved.txt"));
        assert_eq!(kept.ok().as_deref(), Some(&b"work"[..]));
        assert!(
            matches!(disposed, Err(NotDisposed::StillThere)),
            "{disposed:?}"
        );
    }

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
    async fn a_link_in_the_worktree_is_deleted_and_the_folder_it_points_at_is_kept() {
        let scratch = scratch_dir("disposal");
        let modules = scratch.path().join("main/node_modules");
        std::fs::create_dir_all(&modules).unwrap();
        std::fs::write(modules.join("a.js"), "a").unwrap();
        let folder = scratch.path().join("feat");
        std::fs::create_dir(&folder).unwrap();
        std::os::unix::fs::symlink(&modules, folder.join("node_modules")).unwrap();

        dispose_of(&folder, false).await.unwrap();

        assert!(!folder.exists());
        assert_eq!(std::fs::read(modules.join("a.js")).unwrap(), b"a");
    }

    #[tokio::test]
    async fn a_directory_that_cannot_all_be_deleted_is_still_a_checkout() {
        let scratch = scratch_dir("disposal");
        // A folder is read in an order made from its names, so one name proves little.
        for number in 0..20 {
            let folder = scratch.path().join(format!("feat-{number}"));
            let cache = folder.join(format!("cache-{number}"));
            std::fs::create_dir_all(&cache).unwrap();
            std::fs::write(cache.join("module.go"), "package cache").unwrap();
            std::fs::write(folder.join(".git"), "gitdir: elsewhere").unwrap();
            let _read_only = set_mode_until_dropped(&cache, 0o555);

            let disposed = dispose_of(&folder, false).await;

            assert!(
                matches!(disposed, Err(NotDisposed::Refused(_))),
                "{disposed:?}"
            );
            assert!(folder.join(".git").exists(), "beside cache-{number}");
        }
    }

    #[tokio::test]
    async fn a_link_in_the_worktrees_place_goes_and_what_it_points_at_is_kept() {
        let scratch = scratch_dir("disposal");
        let elsewhere = scratch.path().join("elsewhere");
        std::fs::create_dir(&elsewhere).unwrap();
        std::fs::write(elsewhere.join("a.txt"), "a").unwrap();
        let folder = scratch.path().join("feat");
        std::os::unix::fs::symlink(&elsewhere, &folder).unwrap();

        dispose_of(&folder, false).await.unwrap();

        assert!(folder.symlink_metadata().is_err());
        assert!(elsewhere.join("a.txt").exists());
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
