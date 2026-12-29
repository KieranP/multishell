//! A listed path copied into a worktree: a file, a link as a link, or a folder in pieces, each
//! an APFS clone on a Mac and walked elsewhere. See docs/design/hooks.md.

mod folder_listing;
mod made_folders;
mod piece_copier;
mod walk;

use std::fs;
use std::io;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use walk::FolderWalk;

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

pub(super) type StopRequest<'a> = &'a (dyn Fn() -> bool + Sync);

/// `worktree`, links resolved, is what is being written: a folder holding it is copied
/// without it, and it is no copy of itself.
pub(super) fn copy(
    source: &Path,
    destination: &Path,
    worktree: &Path,
    is_stop_requested: StopRequest,
) -> Result<(), CopyFailure> {
    let metadata = fs::symlink_metadata(source)?;
    if !metadata.is_dir() {
        return Ok(copy_entry(source, &metadata, destination)?);
    }
    let left_out = worktree_below(source, worktree);
    if left_out.as_deref() == Some(source) {
        return Ok(());
    }
    let walk = FolderWalk {
        left_out,
        is_stop_requested,
    };
    let copier = piece_copier::PieceCopier {
        piece_limit: piece_copier::PIECE_LIMIT,
        clone: &piece_copier::clone_whole,
        walk,
    };
    copier.copy(source, destination)
}

/// The worktree as a walk down from `source` spells it, where it is in there.
fn worktree_below(source: &Path, worktree: &Path) -> Option<PathBuf> {
    let resolved = fs::canonicalize(source).ok()?;
    Some(source.join(worktree.strip_prefix(resolved).ok()?))
}

/// A link is carried as a link, never followed.
fn copy_entry(source: &Path, metadata: &fs::Metadata, destination: &Path) -> io::Result<()> {
    if metadata.is_symlink() {
        symlink(fs::read_link(source)?, destination)
    } else if metadata.is_file() {
        copy_file_by(copy_file, source, destination)
    } else {
        make_socket_or_fifo(metadata, destination)
    }
}

/// `fs::copy` leaves the times behind here, and a build folder's outputs would look newer than
/// the sources git has just checked out.
#[cfg(target_os = "linux")]
fn copy_file(source: &Path, destination: &Path) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;

    let from = fs::File::open(source)?;
    let to = fs::File::options()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(destination)?;
    io::copy(&mut &from, &mut &to)?;
    made_folders::carry_attributes(&from, &to)
}

/// A clone, or a copy with every attribute.
#[cfg(not(target_os = "linux"))]
fn copy_file(source: &Path, destination: &Path) -> io::Result<()> {
    fs::copy(source, destination).map(drop)
}

fn copy_file_by(
    copy: impl FnOnce(&Path, &Path) -> io::Result<()>,
    source: &Path,
    destination: &Path,
) -> io::Result<()> {
    let copied = copy(source, destination);
    if copied.is_err() {
        // Half a file would read as placed, and nothing places over it.
        let _none_made = fs::remove_file(destination);
    }
    copied
}

/// Made anew, as opening a FIFO to read it waits for a writer.
#[cfg(target_os = "linux")]
fn make_socket_or_fifo(like: &fs::Metadata, destination: &Path) -> io::Result<()> {
    use std::os::unix::fs::FileTypeExt;

    use rustix::fs::{CWD, FileType, Mode, mknodat};

    let kind = match like.file_type() {
        kind if kind.is_socket() => FileType::Socket,
        kind if kind.is_fifo() => FileType::Fifo,
        _ => return Err(rustix::io::Errno::NOTSUP.into()),
    };
    mknodat(CWD, destination, kind, Mode::RUSR | Mode::WUSR, 0)?;
    fs::set_permissions(destination, like.permissions())
}

/// rustix binds nothing that makes either on a Mac; a folder's come with its clone.
#[cfg(not(target_os = "linux"))]
fn make_socket_or_fifo(_like: &fs::Metadata, _destination: &Path) -> io::Result<()> {
    Err(rustix::io::Errno::NOTSUP.into())
}

#[cfg(test)]
mod tests;
