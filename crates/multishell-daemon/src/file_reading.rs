//! A file tab's reads on the worktree's host: what a click opens the file as, and the file on disk
//! against its committed side. See docs/design/files/.

mod clicked_link;
mod default_application_extensions;
mod file_rules;
mod finder_alias;
mod on_disk;
mod opening;
mod page_image;
mod patch;
mod read_answer;
mod reader;
mod staged_marking;
#[cfg(test)]
mod tests;
mod text_decoding;
mod text_extensions;

use std::path::Path;

use multishell_core::model::settings::DiffAlgorithm;
use multishell_git::committed_side::{CommittedSide, resolved_side};
use multishell_git::{ChangeKind, ChangesSince};
use serde::{Deserialize, Serialize};

use on_disk::{FileOnDisk, RepositoryLocation};
use reader::Reader;

use crate::blocking_work::on_blocking_thread;

pub use clicked_link::LinkOpening;
pub(crate) use clicked_link::link_opening;
pub(crate) use file_rules::DrawnImages;
pub use file_rules::{names_a_kind_links_open, opens_as_image};
pub use opening::FileOpening;
pub(crate) use opening::file_opening;
pub(crate) use page_image::page_image;
pub use patch::{DiffLine, LineKind};
pub use read_answer::{CommittedImage, FileContent, FileRead, ImageBytes};

/// git diffs 1 MiB in under 40 ms, but a view of that many rows is costly.
pub const TEXT_SIZE_LIMIT: u64 = 1 << 20;
/// A picture's cost is its pixels, not its file, so its cap is its own.
const IMAGE_SIZE_LIMIT: u64 = 32 << 20;
/// How much of a file's start the open rule reads to judge it text.
const TEXT_START_LENGTH: usize = 8192;

/// What a file tab's read counts from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileReadOrder {
    pub since: ChangesSince,
    pub algorithm: DiffAlgorithm,
}

/// The file on disk against its committed side. `held_object` is the committed image the asker has.
pub(crate) async fn read_file(
    git: &Path,
    worktree: &Path,
    path: &str,
    order: &FileReadOrder,
    drawn: DrawnImages,
    held_object: Option<&str>,
) -> FileRead {
    let is_image = drawn.include(path);
    let limit = match is_image {
        true => IMAGE_SIZE_LIMIT,
        false => TEXT_SIZE_LIMIT,
    };
    let (worktree_owned, path_owned) = (worktree.to_path_buf(), path.to_owned());
    let blocking = on_blocking_thread(move || {
        let on_disk = FileOnDisk::read(&path_owned, &worktree_owned, limit);
        let repository = RepositoryLocation::innermost(&path_owned, &worktree_owned);
        (on_disk, repository)
    })
    .await;
    let Ok((on_disk, repository)) = blocking else {
        return FileRead::of(FileContent::Unreadable, false);
    };
    let reader = Reader {
        git,
        worktree,
        path_in_worktree: path,
        directory: &repository.directory,
        path: &repository.path,
        algorithm: order.algorithm,
        held_object,
    };
    let side = resolved_side(
        git,
        &repository.directory,
        &repository.path,
        &order.since,
        repository.directory == worktree,
        matches!(on_disk, FileOnDisk::Gone),
    )
    .await;
    let mut read = reader.content(on_disk, is_image, side.as_ref().ok()).await;
    if let Ok(side) = &side {
        read.change = match change_by_rows(&read, side) {
            RowsTell::Change(change) => change,
            RowsTell::Nothing => reader.change_by_git(side).await.unwrap_or(None),
        };
    }
    read
}

/// As `read_file` would say, reading at most an empty file. Blocking.
pub(crate) fn is_file_gone(path: &str, worktree: &Path) -> bool {
    const ONLY_AN_EMPTY_FILE: u64 = 0;
    FileOnDisk::read(path, worktree, ONLY_AN_EMPTY_FILE) == FileOnDisk::Gone
}

/// What a read's rows say of its file's change, `Nothing` where only git can.
enum RowsTell {
    Change(Option<ChangeKind>),
    Nothing,
}

fn change_by_rows(read: &FileRead, side: &CommittedSide) -> RowsTell {
    if read.is_file_gone {
        return RowsTell::Change(Some(ChangeKind::Deleted));
    }
    let FileContent::Text {
        lines,
        has_mode_change,
        ..
    } = &read.content
    else {
        return RowsTell::Nothing;
    };
    let is_every_line = |kind| lines.iter().all(|line| line.kind == kind);
    // No rows, or every row alike, may be a file committed empty or one taken
    // out of the index.
    if lines.is_empty() || is_every_line(LineKind::Removed) {
        return RowsTell::Nothing;
    }
    if is_every_line(LineKind::Added) {
        return match side.size {
            None => RowsTell::Change(Some(ChangeKind::Added)),
            Some(_) => RowsTell::Nothing,
        };
    }
    let is_modified = *has_mode_change || !is_every_line(LineKind::Context);
    RowsTell::Change(is_modified.then_some(ChangeKind::Modified))
}
