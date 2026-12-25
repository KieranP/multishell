//! One folder's own entries by name, a link counted as a file.

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStrExt as _;
use std::path::Path;

use rustix::fs::{Dir, FileType, Mode, OFlags, lstat, open};

#[derive(Default)]
pub(super) struct FolderListing {
    pub(super) folders: Vec<OsString>,
    pub(super) files: Vec<OsString>,
    /// Each a socket, a pipe or a device, which no clone takes on its own.
    pub(super) special_files: Vec<OsString>,
}

/// Fails for a link, which may have taken the folder's place since its parent was listed.
pub(super) fn open_folder(folder: &Path) -> io::Result<OwnedFd> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    Ok(open(folder, flags, Mode::empty())?)
}

impl FolderListing {
    pub(super) fn of(folder: &Path) -> io::Result<FolderListing> {
        let mut listing = FolderListing::default();
        for entry in Dir::new(open_folder(folder)?)? {
            let entry = entry?;
            let name = OsStr::from_bytes(entry.file_name().to_bytes());
            if name == "." || name == ".." {
                continue;
            }
            // Some volumes leave the kind for the reader to ask.
            let kind = match entry.file_type() {
                FileType::Unknown => lstat(folder.join(name)).map_or(FileType::RegularFile, |it| {
                    FileType::from_raw_mode(it.st_mode)
                }),
                known => known,
            };
            let kept = match kind {
                FileType::Directory => &mut listing.folders,
                FileType::RegularFile | FileType::Symlink => &mut listing.files,
                _ => &mut listing.special_files,
            };
            kept.push(name.to_os_string());
        }
        Ok(listing)
    }

    /// The folders last.
    pub(super) fn names(&self) -> impl Iterator<Item = &OsString> {
        self.files
            .iter()
            .chain(&self.special_files)
            .chain(&self.folders)
    }
}
