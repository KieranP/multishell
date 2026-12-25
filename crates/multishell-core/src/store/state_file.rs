//! The workspace as JSON on disk, and every rule for a state file that will not read, will
//! not move, is linked or dangles; see docs/design/state-and-store.md.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::broken_file_backup::backup_path;
use super::save_order::{SaveOrder, SaveTicket};
use crate::file_write::write_atomically_creating_directory;
use crate::model::workspace::SavedWorkspace;
use crate::on_disk::{is_known_absent, link_target};
use crate::shared::json::{file_bytes, read_hand_edited};
use crate::shared::system_words::system_words;

/// Why the bytes at a path gave no value: the state file's, or a repository's
/// `.multishell.json`.
#[derive(Debug, thiserror::Error)]
pub enum ReadFailure {
    #[error("could not be read: {}", system_words(.0))]
    Read(#[from] io::Error),
    #[error("could not be decoded: {0}")]
    Decode(#[from] serde_json::Error),
}

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    /// Set aside to `backup`, which frees the path for this session's saves.
    #[error("the state file {failure}, and was moved to {}", backup.display())]
    Unreadable {
        backup: PathBuf,
        failure: ReadFailure,
    },
    /// Unreadable and unmovable both, so it still stands where a save would
    /// land: nothing may write that path while it is there.
    #[error("the state file {} {failure}, and could not be moved aside", path.display())]
    Unmovable { path: PathBuf, failure: ReadFailure },
    /// The file, or a folder on its path, is a link to nothing: a volume not
    /// mounted or a branch without it. Nothing is saved through it meanwhile.
    #[error("the state file's link {} points at {}, which is not there", link.display(), target.display())]
    DanglingLink { link: PathBuf, target: PathBuf },
}

#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error("the workspace could not be encoded: {0}")]
    Encode(#[from] serde_json::Error),
    /// A link on the path stopped resolving after launch read it: the write
    /// would remake its folder where a dotfiles repo or a volume was.
    #[error("the state file's link {} points at {}, which has gone", link.display(), target.display())]
    DanglingLink { link: PathBuf, target: PathBuf },
    #[error("the state file could not be written: {}", system_words(.0))]
    Write(#[from] io::Error),
}

#[derive(Debug)]
pub struct StateFile {
    path: PathBuf,
    order: SaveOrder,
}

impl StateFile {
    pub fn new(path: PathBuf) -> StateFile {
        StateFile {
            path,
            order: SaveOrder::default(),
        }
    }

    /// What Settings prints as the state file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether a file may stand where a save would write, all but a known
    /// absence. Asked after a failed load, when what is there is the user's.
    pub(crate) fn may_be_on_disk(&self) -> bool {
        !is_known_absent(&self.path)
    }

    /// A link at the path, or at a folder on it, and where it points while
    /// nothing is there. `None` for a file there, or no link on the path.
    pub(crate) fn dangling_link(&self) -> Option<(PathBuf, PathBuf)> {
        if self.may_be_on_disk() {
            return None;
        }
        let mut step = self.path.as_path();
        while let Some(parent) = step.parent() {
            if fs::read_link(step).is_ok() && fs::metadata(step).is_err() {
                return Some((step.to_path_buf(), link_target(step)));
            }
            step = parent;
        }
        None
    }

    /// The workspace as the file holds it, not yet repaired. A file that will
    /// not read or decode is set aside, never overwritten.
    pub fn load(&self) -> Result<SavedWorkspace, LoadError> {
        if let Some((link, target)) = self.dangling_link() {
            return Err(LoadError::DanglingLink { link, target });
        }
        if !self.may_be_on_disk() {
            return Ok(SavedWorkspace::default());
        }
        let failure = match self.read() {
            Ok(workspace) => return Ok(workspace),
            Err(failure) => failure,
        };
        // Computed once: the name carries a timestamp, and the error must
        // name the file that was written.
        let backup = backup_path(&self.path);
        match self.set_aside(&backup) {
            Ok(()) => Err(LoadError::Unreadable { backup, failure }),
            Err(_) => Err(LoadError::Unmovable {
                path: self.path.clone(),
                failure,
            }),
        }
    }

    /// The read is inside the failure for the reason the decode is: a file
    /// that will not open is as much in the way of a save.
    fn read(&self) -> Result<SavedWorkspace, ReadFailure> {
        let bytes = fs::read(&self.path)?;
        Ok(read_hand_edited(&bytes)?)
    }

    /// A link stays and its target's bytes are copied aside, so saves still
    /// reach the target; moving the link left a plain file in its place.
    fn set_aside(&self, backup: &Path) -> io::Result<()> {
        if fs::read_link(&self.path).is_ok() {
            fs::copy(link_target(&self.path), backup).map(drop)
        } else {
            fs::rename(&self.path, backup)
        }
    }

    pub(crate) fn issue_ticket(&self) -> SaveTicket {
        self.order.issue()
    }

    /// Saves now, in order after whatever is in flight.
    pub fn save(&self, workspace: &SavedWorkspace) -> Result<Option<usize>, SaveError> {
        self.save_as(workspace, &self.issue_ticket())
    }

    /// The encode is outside the lock, so two saves encode side by side and only the writes
    /// queue. The bytes written, `None` where a later save landed first.
    pub(crate) fn save_as(
        &self,
        workspace: &SavedWorkspace,
        ticket: &SaveTicket,
    ) -> Result<Option<usize>, SaveError> {
        let bytes = file_bytes(workspace)?;
        self.order.land(ticket, || {
            if let Some((link, target)) = self.dangling_link() {
                return Err(SaveError::DanglingLink { link, target });
            }
            write_atomically_creating_directory(&link_target(&self.path), &bytes)?;
            Ok(bytes.len())
        })
    }
}
