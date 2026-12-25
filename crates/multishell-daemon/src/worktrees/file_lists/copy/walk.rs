//! A folder copied entry by entry: how it goes where no clone takes it.

use std::fs;
use std::path::{Path, PathBuf};

use multishell_core::on_disk::is_entry_known_absent;

use super::folder_listing::FolderListing;
use super::made_folders::{MadeFolder, finish, remove_half_copied};
use super::{CopyFailure, StopRequest, copy_entry};

pub(super) struct FolderWalk<'a> {
    /// The worktree being copied into, or a folder holding it would be copied without end.
    pub(super) left_out: Option<PathBuf>,
    pub(super) is_stop_requested: StopRequest<'a>,
}

impl FolderWalk<'_> {
    /// Asks for a stop before each entry, and takes away what it made where it fails.
    pub(super) fn copy(&self, source: &Path, destination: &Path) -> Result<(), CopyFailure> {
        let mut made = Vec::new();
        let walked = self.place(source, destination, &mut made);
        if walked.is_ok() {
            finish(&made);
        } else if !made.is_empty() {
            remove_half_copied(destination);
        }
        walked
    }

    pub(super) fn leaves_out(&self, path: &Path) -> bool {
        self.left_out.as_deref() == Some(path)
    }

    /// An entry gone since it was listed is passed over, as a build's temporary file goes.
    fn place(
        &self,
        source: &Path,
        destination: &Path,
        made: &mut Vec<MadeFolder>,
    ) -> Result<(), CopyFailure> {
        match self.place_listed(source, destination, made) {
            Err(CopyFailure::Failed(_)) if is_entry_known_absent(source) => Ok(()),
            placed => placed,
        }
    }

    fn place_listed(
        &self,
        source: &Path,
        destination: &Path,
        made: &mut Vec<MadeFolder>,
    ) -> Result<(), CopyFailure> {
        let metadata = fs::symlink_metadata(source)?;
        if !metadata.is_dir() {
            return Ok(copy_entry(source, &metadata, destination)?);
        }
        let listing = match FolderListing::of(source) {
            Ok(listing) => listing,
            Err(error) => {
                return match fs::symlink_metadata(source) {
                    Ok(now) if !now.is_dir() => Ok(copy_entry(source, &now, destination)?),
                    _ => Err(error.into()),
                };
            }
        };
        made.push(MadeFolder::make(source, destination)?);
        for name in listing.names() {
            if (self.is_stop_requested)() {
                return Err(CopyFailure::Stopped);
            }
            let entry = source.join(name);
            if !self.leaves_out(&entry) {
                self.place(&entry, &destination.join(name), made)?;
            }
        }
        Ok(())
    }
}
