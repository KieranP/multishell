//! A listed path copied into a worktree: a file, a link as a link, or a
//! directory entry by entry, which a Cancel ends at the next file.

use std::fs;
use std::io;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub(super) enum CopyFailure {
    Stopped,
    Failed(io::Error),
}

impl From<io::Error> for CopyFailure {
    fn from(error: io::Error) -> CopyFailure {
        CopyFailure::Failed(error)
    }
}

/// A directory is walked rather than cloned whole; each file is cloned where
/// the disk can, as `fs::copy` does on APFS. See Docs/design/hooks.md.
pub(super) fn copy(
    source: &Path,
    destination: &Path,
    is_stop_requested: &dyn Fn() -> bool,
) -> Result<(), CopyFailure> {
    let kind = fs::symlink_metadata(source)?.file_type();
    if !kind.is_dir() {
        return Ok(copy_entry(source, destination)?);
    }
    let mut made = Vec::new();
    let walked = copy_tree(source, destination, is_stop_requested, &mut made);
    if walked.is_err() {
        // Half a directory would read as placed, and nothing places over it.
        let _ = fs::remove_dir_all(destination);
        return walked;
    }
    // Modes go on last, deepest first: a 0555 folder made first takes no children.
    for (directory, source) in made.iter().rev() {
        if let Ok(metadata) = fs::metadata(source) {
            let _ = fs::set_permissions(directory, metadata.permissions());
        }
    }
    Ok(())
}

/// A link is carried as a link, never followed.
fn copy_entry(source: &Path, destination: &Path) -> io::Result<()> {
    if fs::symlink_metadata(source)?.file_type().is_symlink() {
        symlink(fs::read_link(source)?, destination)
    } else {
        fs::copy(source, destination).map(|_| ())
    }
}

fn copy_tree(
    source: &Path,
    destination: &Path,
    is_stop_requested: &dyn Fn() -> bool,
    made: &mut Vec<(PathBuf, PathBuf)>,
) -> Result<(), CopyFailure> {
    fs::create_dir(destination)?;
    made.push((destination.to_path_buf(), source.to_path_buf()));
    for entry in fs::read_dir(source)? {
        if is_stop_requested() {
            return Err(CopyFailure::Stopped);
        }
        let entry = entry?;
        let target = destination.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target, is_stop_requested, made)?;
        } else {
            copy_entry(&entry.path(), &target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn a_directory_is_copied_whole_its_links_kept_as_links_and_its_modes_last() {
        let scratch = tempfile::tempdir().unwrap();
        let source = scratch.path().join("cache");
        fs::create_dir_all(source.join("locked")).unwrap();
        fs::write(source.join("locked/data"), "x").unwrap();
        symlink("locked/data", source.join("link")).unwrap();
        fs::set_permissions(source.join("locked"), fs::Permissions::from_mode(0o555)).unwrap();
        let destination = scratch.path().join("copy");

        copy(&source, &destination, &|| false).unwrap();

        assert_eq!(
            fs::read_to_string(destination.join("locked/data")).unwrap(),
            "x"
        );
        assert_eq!(
            fs::read_link(destination.join("link")).unwrap(),
            Path::new("locked/data")
        );
        let mode = fs::metadata(destination.join("locked"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o555);
        for directory in [&source, &destination] {
            fs::set_permissions(directory.join("locked"), fs::Permissions::from_mode(0o755))
                .unwrap();
        }
    }

    #[test]
    fn a_copy_stopped_part_way_takes_away_what_it_had_copied() {
        let scratch = tempfile::tempdir().unwrap();
        let source = scratch.path().join("cache");
        fs::create_dir_all(&source).unwrap();
        for name in ["a", "b", "c"] {
            fs::write(source.join(name), name).unwrap();
        }
        let destination = scratch.path().join("copy");
        let asked = Cell::new(0);

        let copied = copy(&source, &destination, &|| {
            asked.set(asked.get() + 1);
            asked.get() > 1
        });

        assert!(matches!(copied, Err(CopyFailure::Stopped)));
        assert!(!destination.exists());
    }
}
