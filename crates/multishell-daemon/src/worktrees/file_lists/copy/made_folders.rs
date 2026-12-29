//! The folders a copy makes by hand: private until filled, given their source's attributes
//! last, and taken away where the copy does not end.

use std::fs::{self, DirBuilder, File, FileTimes, Permissions};
use std::io;
use std::os::fd::AsFd;
use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

use rustix::fs::{XattrFlags, fgetxattr, fgetxattr_query, flistxattr, flistxattr_query, fsetxattr};

use super::folder_listing::{FolderListing, open_folder};

/// Closed to other accounts, or a private folder's files would be open to them for as long as
/// its copy takes.
const UNFILLED_FOLDER_MODE: u32 = 0o700;

pub(super) struct MadeFolder {
    source: PathBuf,
    destination: PathBuf,
}

impl MadeFolder {
    pub(super) fn make(source: &Path, destination: &Path) -> io::Result<MadeFolder> {
        DirBuilder::new()
            .mode(UNFILLED_FOLDER_MODE)
            .create(destination)?;
        Ok(MadeFolder {
            source: source.to_path_buf(),
            destination: destination.to_path_buf(),
        })
    }

    fn take_attributes_of_source(&self) -> io::Result<()> {
        let (from, to) = (open_folder(&self.source)?, open_folder(&self.destination)?);
        carry_attributes(&File::from(from), &File::from(to))
    }
}

/// Each on its own, so a volume that takes no extended attributes still gets the mode, which
/// goes last, as one that is read-only takes none.
pub(super) fn carry_attributes(from: &File, to: &File) -> io::Result<()> {
    let _volume_takes_none = copy_extended_attributes(from, to);
    let metadata = from.metadata()?;
    if let (Ok(accessed), Ok(modified)) = (metadata.accessed(), metadata.modified()) {
        let times = FileTimes::new().set_accessed(accessed);
        let _dated_now = to.set_times(times.set_modified(modified));
    }
    to.set_permissions(metadata.permissions())
}

/// `made` lists each folder after the one it is in. Deepest first and only once all are
/// filled, as a 0555 folder takes no children.
pub(super) fn finish(made: &[MadeFolder]) {
    for folder in made.iter().rev() {
        let _keeps_its_own = folder.take_attributes_of_source();
    }
}

fn copy_extended_attributes(from: impl AsFd, to: impl AsFd) -> io::Result<()> {
    let mut names = vec![0; flistxattr_query(&from)?];
    let length = flistxattr(&from, &mut names[..])?;
    names.truncate(length);
    for name in names.split(|it| *it == 0) {
        if name.is_empty() {
            continue;
        }
        let mut value = vec![0; fgetxattr_query(&from, name)?];
        let length = fgetxattr(&from, name, &mut value[..])?;
        value.truncate(length);
        let _refused = fsetxattr(&to, name, &value, XattrFlags::empty());
    }
    Ok(())
}

/// Half a folder would read as placed, and nothing places over it.
pub(super) fn remove_half_copied(destination: &Path) {
    if fs::remove_dir_all(destination).is_ok() {
        return;
    }
    // A cloned file locked in Finder is not deleted, nor is anything in a read-only folder.
    unlock(destination);
    make_writable(destination);
    let _left_behind = fs::remove_dir_all(destination);
}

/// By the system's own tool: neither std nor rustix binds `chflags`.
#[cfg(target_os = "macos")]
fn unlock(folder: &Path) {
    let _still_locked = std::process::Command::new("/usr/bin/chflags")
        .args(["-R", "-P", "nouchg,nouappnd"])
        .arg(folder)
        .output();
}

/// Only root locks a file here, and its copy is not locked.
#[cfg(not(target_os = "macos"))]
fn unlock(_folder: &Path) {}

fn make_writable(folder: &Path) {
    let _still_read_only =
        fs::set_permissions(folder, Permissions::from_mode(UNFILLED_FOLDER_MODE));
    let Ok(listing) = FolderListing::of(folder) else {
        return;
    };
    for name in &listing.folders {
        make_writable(&folder.join(name));
    }
}
