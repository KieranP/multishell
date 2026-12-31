//! One file's rows or image, from the disk and the side it is compared with.

use std::path::Path;

use multishell_core::model::settings::DiffAlgorithm;
use multishell_git::committed_side::{
    CommittedSide, change_letter, committed_object_id, object_bytes, patches,
};
use multishell_git::{ChangeKind, GitRefusal, is_ignored};

use super::file_rules::text_start;
use super::on_disk::{FileOnDisk, is_spelled_as_given};
use super::patch::{self, LineKind, ParsedPatch, plain_lines};
use super::read_answer::{CommittedImage, FileContent, FileRead, ImageBytes};
use super::staged_marking::marked_from_patch;
use super::text_decoding::{TextEncoding, decode, reads_as_older_text, reads_as_text};
use super::{IMAGE_SIZE_LIMIT, TEXT_SIZE_LIMIT};
use crate::blocking_work::on_blocking_thread;

/// One read's git and file, in the repository the file belongs to.
pub(super) struct Reader<'a> {
    pub(super) git: &'a Path,
    pub(super) worktree: &'a Path,
    pub(super) path_in_worktree: &'a str,
    pub(super) directory: &'a Path,
    pub(super) path: &'a str,
    pub(super) algorithm: DiffAlgorithm,
    /// git's id for the committed image the asker holds.
    pub(super) held_object: Option<&'a str>,
}

impl Reader<'_> {
    /// `side` is `None` where git could not say what the file counts from.
    pub(super) async fn content(
        &self,
        on_disk: FileOnDisk,
        is_image: bool,
        side: Option<&CommittedSide>,
    ) -> FileRead {
        let data = match on_disk {
            FileOnDisk::Bytes(bytes) => Some(bytes),
            FileOnDisk::Gone => None,
            FileOnDisk::Unreadable => return FileRead::of(FileContent::Unreadable, false),
            FileOnDisk::TooLarge(bytes) => {
                return FileRead::of(FileContent::TooLarge { bytes }, false);
            }
        };
        // Text wins where an image's name holds bytes reading as text.
        let reads_as_image = is_image && data.as_ref().is_none_or(|bytes| !starts_as_text(bytes));
        if let Some(bytes) = &data
            && !reads_as_image
            && bytes.len() as u64 > TEXT_SIZE_LIMIT
        {
            return FileRead::of(
                FileContent::TooLarge {
                    bytes: bytes.len() as u64,
                },
                false,
            );
        }
        let is_gone = data.is_none();
        if reads_as_image {
            let committed = self.committed_image(data.as_deref(), side).await;
            if data.is_some() || committed != CommittedImage::Absent {
                let on_disk = data.map(ImageBytes);
                return FileRead::of(FileContent::Image { on_disk, committed }, is_gone);
            }
        }
        let Some(side) = side else {
            return FileRead::of(FileContent::Unreadable, is_gone);
        };
        match self.text(data, side).await {
            Ok(read) => read,
            Err(_) => FileRead::of(FileContent::Unreadable, is_gone),
        }
    }

    /// For a file still on disk whose rows cannot tell.
    pub(super) async fn change_by_git(
        &self,
        side: &CommittedSide,
    ) -> Result<Option<ChangeKind>, GitRefusal> {
        let commit = side.commit.as_deref();
        let said = change_letter(self.git, self.directory, self.path, commit).await?;
        // Out of the index but on disk, it is the new file it is, as in the list.
        let is_new = match said {
            Some('D') => true,
            None => side.size.is_none(),
            Some('A') => return Ok(Some(ChangeKind::Added)),
            Some(_) => return Ok(Some(ChangeKind::Modified)),
        };
        if is_new && !is_ignored(self.git, self.directory, self.path).await? {
            return Ok(Some(ChangeKind::Added));
        }
        Ok(said.map(|_| ChangeKind::Deleted))
    }

    async fn committed_image(
        &self,
        on_disk: Option<&[u8]>,
        side: Option<&CommittedSide>,
    ) -> CommittedImage {
        let Some(side) = side else {
            return CommittedImage::Unreadable;
        };
        if side.size.is_none_or(|size| size > IMAGE_SIZE_LIMIT) {
            return CommittedImage::Absent;
        }
        let commit = side.commit.as_deref();
        let object = match committed_object_id(self.git, self.directory, self.path, commit).await {
            Err(_) => return CommittedImage::Unreadable,
            Ok(None) => return CommittedImage::Absent,
            Ok(Some(object)) => object,
        };
        if self.held_object == Some(object.as_str()) {
            return CommittedImage::AsHeld;
        }
        match object_bytes(self.git, self.directory, &object).await {
            Err(_) => CommittedImage::Unreadable,
            Ok(bytes) if on_disk == Some(bytes.as_slice()) => {
                CommittedImage::SameAsOnDisk { object }
            }
            Ok(bytes) if starts_as_text(&bytes) => CommittedImage::Absent,
            Ok(bytes) => CommittedImage::Bytes {
                object,
                bytes: ImageBytes(bytes),
            },
        }
    }

    async fn text(
        &self,
        data: Option<Vec<u8>>,
        side: &CommittedSide,
    ) -> Result<FileRead, GitRefusal> {
        let Some(data) = data else {
            return self.gone_text(side).await;
        };
        if let Some(size) = side.size
            && size > TEXT_SIZE_LIMIT
        {
            return Ok(FileRead::of(FileContent::TooLarge { bytes: size }, false));
        }
        let Some((text, encoding)) = decode(&data) else {
            let bytes = data.len() as u64;
            return Ok(FileRead::of(FileContent::Binary { bytes }, false));
        };
        let marks_staging = side.marks_staging;
        let patches = patches(
            self.git,
            self.directory,
            self.path,
            side.commit.as_deref(),
            self.algorithm,
        )
        .await?;
        let rows = |lines, has_mode_change| FileContent::Text {
            lines,
            marks_staging,
            has_mode_change,
        };
        let content = match patch::parse(&patches.on_disk, encoding) {
            ParsedPatch::Binary => FileContent::Binary {
                bytes: data.len() as u64,
            },
            ParsedPatch::Lines(lines) => {
                // Out of the index but on disk, git prints it deleted: it is the new file it is,
                // unless git ignores it, which the list shows deleted too.
                let is_wholly_removed =
                    !data.is_empty() && lines.iter().all(|it| it.kind == LineKind::Removed);
                let marked = marked_from_patch(lines, patches.staged.as_deref(), encoding, side);
                if is_wholly_removed && !self.is_spelled_as_given().await {
                    // A case-only rename's old name: the disk opened the new spelling's bytes.
                    return Ok(FileRead::of(rows(marked, false), true));
                }
                if is_wholly_removed && !is_ignored(self.git, self.directory, self.path).await? {
                    rows(plain_lines(&text, LineKind::Added), false)
                } else {
                    rows(marked, false)
                }
            }
            ParsedPatch::ModeOnly => rows(plain_lines(&text, LineKind::Context), true),
            ParsedPatch::Unchanged => {
                let is_new =
                    side.size.is_none() && !is_ignored(self.git, self.directory, self.path).await?;
                let kind = match is_new {
                    true => LineKind::Added,
                    false => LineKind::Context,
                };
                rows(plain_lines(&text, kind), false)
            }
        };
        Ok(FileRead::of(content, false))
    }

    /// Asked only of a file git calls deleted, as it may list the file's whole folder.
    async fn is_spelled_as_given(&self) -> bool {
        let (path, worktree) = (self.path_in_worktree.to_owned(), self.worktree.to_owned());
        on_blocking_thread(move || is_spelled_as_given(&path, &worktree))
            .await
            .unwrap_or(true)
    }

    /// The committed text, every line removed, or a notice.
    async fn gone_text(&self, side: &CommittedSide) -> Result<FileRead, GitRefusal> {
        let Some(size) = side.size else {
            return Ok(FileRead::of(FileContent::Missing, true));
        };
        if size > TEXT_SIZE_LIMIT {
            return Ok(FileRead::of(FileContent::TooLarge { bytes: size }, true));
        }
        // Naming `HEAD` skips the staged diff, which rows marking no staging never read.
        let commit = match side.marks_staging {
            true => None,
            false => Some(side.commit.as_deref().unwrap_or("HEAD")),
        };
        let patches = patches(self.git, self.directory, self.path, commit, self.algorithm).await?;
        // The patch holds the committed bytes, so it is read as the file would be.
        let encoding = decode(&patches.on_disk).map_or(TextEncoding::Utf8, |it| it.1);
        let content = match patch::parse(&patches.on_disk, encoding) {
            ParsedPatch::Binary => FileContent::Binary { bytes: size },
            ParsedPatch::Lines(lines) => FileContent::Text {
                lines: marked_from_patch(lines, patches.staged.as_deref(), encoding, side),
                marks_staging: side.marks_staging,
                has_mode_change: false,
            },
            ParsedPatch::ModeOnly | ParsedPatch::Unchanged => FileContent::Missing,
        };
        Ok(FileRead::of(content, true))
    }
}

fn starts_as_text(bytes: &[u8]) -> bool {
    let (start, is_cut) = text_start(bytes);
    reads_as_text(start, is_cut) || reads_as_older_text(start)
}
