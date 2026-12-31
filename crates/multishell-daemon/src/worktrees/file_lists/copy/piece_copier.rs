//! Copies a folder a few pieces at a time: on a Mac one clone of it all holds up every other
//! write on the disk until it ends, and on Linux one walk is slow. See docs/design/hooks.md.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;

use multishell_core::on_disk::is_entry_known_absent;
#[cfg(target_os = "macos")]
use rustix::fs::{CWD, CloneFlags, Mode, OFlags, fclonefileat, open};

use super::CopyFailure;
use super::folder_listing::FolderListing;
use super::made_folders::{MadeFolder, finish, remove_half_copied};
use super::walk::FolderWalk;

/// Why this many: docs/design/hooks.md.
pub(super) const PIECE_LIMIT: usize = 2_000;
/// A third starves every other writer as one whole clone does.
#[cfg(target_os = "macos")]
const WORKERS: usize = 2;
/// Eight are no faster: docs/design/hooks.md.
#[cfg(not(target_os = "macos"))]
const WORKERS: usize = 4;

type CloneOf<'a> = &'a (dyn Fn(&Path, &Path) -> bool + Sync);

pub(super) struct PieceCopier<'a> {
    pub(super) piece_limit: usize,
    pub(super) clone: CloneOf<'a>,
    /// Takes what a clone refuses.
    pub(super) walk: FolderWalk<'a>,
}

struct Piece {
    source: PathBuf,
    destination: PathBuf,
}

#[derive(Default)]
struct Progress {
    waiting: Vec<Piece>,
    next_level: Vec<Piece>,
    made: Vec<MadeFolder>,
    failure: Option<CopyFailure>,
}

/// Makes nothing where it fails: a link, another volume, a disk not APFS, or anything
/// unreadable.
#[cfg(target_os = "macos")]
pub(super) fn clone_whole(source: &Path, destination: &Path) -> bool {
    // A pipe opened to read waits for a writer unless told not to.
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    open(source, flags, Mode::empty())
        .is_ok_and(|opened| fclonefileat(opened, CWD, destination, CloneFlags::empty()).is_ok())
}

/// Linux clones no folder. The walk has each file cloned, where the disk can.
#[cfg(not(target_os = "macos"))]
pub(super) fn clone_whole(_source: &Path, _destination: &Path) -> bool {
    false
}

impl Piece {
    fn child(&self, name: impl AsRef<Path>) -> Piece {
        Piece {
            source: self.source.join(&name),
            destination: self.destination.join(&name),
        }
    }
}

fn locked(progress: &Mutex<Progress>) -> MutexGuard<'_, Progress> {
    progress.lock().unwrap_or_else(PoisonError::into_inner)
}

impl PieceCopier<'_> {
    /// Where it fails, takes away what it made and nothing that was there before it.
    pub(super) fn copy(&self, source: &Path, destination: &Path) -> Result<(), CopyFailure> {
        let mut level = vec![Piece {
            source: source.to_path_buf(),
            destination: destination.to_path_buf(),
        }];
        let mut made = Vec::new();
        while !level.is_empty() {
            let done = self.place_level(level);
            made.extend(done.made);
            if let Some(failure) = done.failure {
                if !made.is_empty() {
                    remove_half_copied(destination);
                }
                return Err(failure);
            }
            level = done.next_level;
        }
        finish(&made);
        Ok(())
    }

    fn place_level(&self, level: Vec<Piece>) -> Progress {
        let helpers = (WORKERS - 1).min(level.len() - 1);
        let progress = Mutex::new(Progress {
            waiting: level.into_iter().rev().collect(),
            ..Progress::default()
        });
        thread::scope(|scope| {
            for _ in 0..helpers {
                // With no thread to be had, this one does it all.
                let _started = thread::Builder::new()
                    .name("multishell-copy".to_owned())
                    .spawn_scoped(scope, || self.place_waiting(&progress));
            }
            self.place_waiting(&progress);
        });
        progress
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn place_waiting(&self, progress: &Mutex<Progress>) {
        let next = || {
            let mut progress = locked(progress);
            match progress.failure {
                None => progress.waiting.pop(),
                Some(_) => None,
            }
        };
        while let Some(piece) = next() {
            if let Err(failure) = self.place(&piece, progress) {
                locked(progress).failure.get_or_insert(failure);
            }
        }
    }

    /// Whole, or its files here and its folders left for the next level.
    fn place(&self, piece: &Piece, progress: &Mutex<Progress>) -> Result<(), CopyFailure> {
        self.stop_where_asked()?;
        let Some(listing) = self.split_listing(&piece.source)? else {
            return self.place_whole(piece);
        };
        let made = MadeFolder::make(&piece.source, &piece.destination)?;
        locked(progress).made.push(made);
        for name in listing.files.iter().chain(&listing.special_files) {
            self.stop_where_asked()?;
            self.place_whole(&piece.child(name))?;
        }
        let folders = listing.folders.iter().map(|name| piece.child(name));
        locked(progress)
            .next_level
            .extend(folders.filter(|it| !self.walk.leaves_out(&it.source)));
        Ok(())
    }

    fn stop_where_asked(&self) -> Result<(), CopyFailure> {
        match (self.walk.is_stop_requested)() {
            true => Err(CopyFailure::Stopped),
            false => Ok(()),
        }
    }

    /// `None` for a folder that goes whole: a small one, one with too many files of its own to
    /// clone singly, or one with a special file. One holding what is left out never does.
    fn split_listing(&self, folder: &Path) -> Result<Option<FolderListing>, CopyFailure> {
        let left_out = self.walk.left_out.as_ref();
        if left_out.is_some_and(|it| it.starts_with(folder)) {
            return Ok(Some(FolderListing::of(folder)?));
        }
        if !holds_more_than(self.piece_limit, folder) {
            return Ok(None);
        }
        Ok(FolderListing::of(folder).ok().filter(|listing| {
            listing.files.len() <= self.piece_limit && listing.special_files.is_empty()
        }))
    }

    fn place_whole(&self, piece: &Piece) -> Result<(), CopyFailure> {
        let Piece {
            source,
            destination,
        } = piece;
        if (self.clone)(source, destination) || is_entry_known_absent(source) {
            return Ok(());
        }
        self.walk.copy(source, destination)
    }
}

/// Whether the whole tree under `folder` holds more than `limit` entries, read no further than
/// it takes to tell.
fn holds_more_than(limit: usize, folder: &Path) -> bool {
    let mut count = 0;
    let mut unread = vec![folder.to_path_buf()];
    while let Some(folder) = unread.pop() {
        let Ok(listing) = FolderListing::of(&folder) else {
            continue;
        };
        count += listing.folders.len() + listing.files.len();
        if count > limit {
            return true;
        }
        unread.extend(listing.folders.iter().map(|name| folder.join(name)));
    }
    false
}

#[cfg(test)]
mod tests;
