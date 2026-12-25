//! A file tab's reads on the worktree's host: what a click opens the file as, and the file on disk
//! against its committed side. See docs/design/files/.

mod clicked_link;
mod file_rules;
mod finder_alias;
mod on_disk;
mod page_image;
mod patch;
#[cfg(test)]
mod tests;
mod text_decoding;
mod text_extensions;

use std::path::{Path, PathBuf};

use multishell_core::model::settings::DiffAlgorithm;
use multishell_git::committed_side::{
    CommittedSide, change_letter, committed_bytes, object_bytes, patches, resolved_side,
    stored_copy,
};
use multishell_git::{ChangeKind, ChangesSince, GitRefusal, is_ignored};
use serde::{Deserialize, Serialize};

use on_disk::{FileOnDisk, RepositoryLocation, is_spelled_as_given};
use patch::{ParsedPatch, marking_staged, plain_lines};
use text_decoding::{decode, reads_as_older_text, reads_as_text};

use crate::blocking_work::on_blocking_thread;

pub(crate) use clicked_link::link_opening;
pub use clicked_link::{LinkOpening, names_a_kind_links_open};
pub(crate) use file_rules::DrawnImages;
pub use file_rules::opens_as_image;
use file_rules::opens_in_default_application;
pub(crate) use on_disk::link_target;
pub(crate) use page_image::page_image;
pub use patch::{DiffLine, LineKind};

/// git diffs 1 MiB in under 40 ms, but a view of that many rows is costly.
pub const TEXT_SIZE_LIMIT: u64 = 1 << 20;
/// A picture's cost is its pixels, not its file, so its cap is its own.
const IMAGE_SIZE_LIMIT: u64 = 32 << 20;
/// How much of a file's start the open rule reads to judge it text.
const TEXT_START_LENGTH: usize = 8192;

/// What a click on a worktree's file opens, `path` being where its links lead.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileOpening {
    Text {
        path: String,
    },
    Image {
        path: String,
    },
    /// Handed to the desktop's app for it, never a tab: a PDF's start can read as text.
    DefaultApplication {
        #[serde(with = "multishell_core::shared::wire_path")]
        file: PathBuf,
    },
    /// Not text, gone with no copy in git, or behind a link leading out.
    Refused,
}

/// What a file tab's read counts from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileReadOrder {
    pub since: ChangesSince,
    pub algorithm: DiffAlgorithm,
}

/// A file tab's read: its content, and whether the file has gone from disk.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRead {
    pub content: FileContent,
    pub is_file_gone: bool,
    /// Against what the read counts from; `None` where nothing changed or git
    /// could not say.
    pub change: Option<ChangeKind>,
}

/// What a file tab shows: rows, an image, or a notice in their place.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileContent {
    Text {
        lines: Vec<DiffLine>,
        /// Against `HEAD`, a changed line says whether the index holds it.
        marks_staging: bool,
        /// Only the mode changed: the rows are plain, with a note.
        has_mode_change: bool,
    },
    Image {
        on_disk: Option<ImageBytes>,
        committed: CommittedImage,
    },
    /// Not text: a zero byte early on, or git calls it binary.
    Binary { bytes: u64 },
    /// Neither on disk nor on the committed side.
    Missing,
    /// Past the cap, on disk or on the committed side.
    TooLarge { bytes: u64 },
    /// git could not say what the file counts from, or the disk refused it.
    Unreadable,
}

/// An image's copy on the committed side.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommittedImage {
    /// In no commit, past the cap, or text under an image's name.
    Absent,
    /// Its bytes are not sent twice.
    SameAsOnDisk,
    Bytes(ImageBytes),
    /// git could not say.
    Unreadable,
}

/// An image's file, base64 in the reply's JSON as a reply is one frame.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageBytes(#[serde(with = "base64_bytes")] pub Vec<u8>);

mod base64_bytes {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(bytes))
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(deserializer)?;
        STANDARD.decode(text).map_err(serde::de::Error::custom)
    }
}

impl FileRead {
    fn of(content: FileContent, is_file_gone: bool) -> FileRead {
        FileRead {
            content,
            is_file_gone,
            change: None,
        }
    }
}

/// What a click on `clicked` opens, by the clicked-link rule: images by name,
/// text by type or start, a gone file by git's copy.
pub(crate) async fn file_opening(
    git: &Path,
    worktree: &Path,
    clicked: &str,
    drawn: DrawnImages,
) -> FileOpening {
    let (worktree_owned, clicked_owned) = (worktree.to_path_buf(), clicked.to_owned());
    let probed = on_blocking_thread(move || {
        let path = link_target(&clicked_owned, &worktree_owned)?;
        let full = worktree_owned.join(&path);
        let start = file_rules::file_start(&full);
        Some((path, full, start))
    })
    .await;
    let Ok(Some((path, full, start))) = probed else {
        return FileOpening::Refused;
    };
    if opens_in_default_application(&path) {
        return match start {
            Some(_) => FileOpening::DefaultApplication { file: full },
            None => FileOpening::Refused,
        };
    }
    if let Some(start) = start {
        if drawn.include(&path) {
            return FileOpening::Image { path };
        }
        return match file_rules::opens_as_text(&path, &start.bytes, start.is_cut) {
            true => FileOpening::Text { path },
            false => FileOpening::Refused,
        };
    }
    let repository = RepositoryLocation::innermost(&path, worktree);
    let (directory, inner) = (&repository.directory, repository.path.as_str());
    let Some(copy) = stored_copy(git, directory, inner).await else {
        return FileOpening::Refused;
    };
    if drawn.include(&path) {
        return FileOpening::Image { path };
    }
    // The tab says it is too large, as it does of one on disk.
    if copy.size > TEXT_SIZE_LIMIT {
        return FileOpening::Text { path };
    }
    let Ok(bytes) = object_bytes(git, directory, &copy.object).await else {
        return FileOpening::Refused;
    };
    let start = &bytes[..bytes.len().min(TEXT_START_LENGTH)];
    match file_rules::opens_as_text(&path, start, start.len() < bytes.len()) {
        true => FileOpening::Text { path },
        false => FileOpening::Refused,
    }
}

/// The file on disk against its committed side.
pub(crate) async fn read_file(
    git: &Path,
    worktree: &Path,
    path: &str,
    order: &FileReadOrder,
    drawn: DrawnImages,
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
        let is_spelled = !matches!(on_disk, FileOnDisk::Bytes(_))
            || is_spelled_as_given(&path_owned, &worktree_owned);
        (on_disk, repository, is_spelled)
    })
    .await;
    let Ok((on_disk, repository, is_spelled_as_given)) = blocking else {
        return FileRead::of(FileContent::Unreadable, false);
    };
    let reader = Reader {
        git,
        directory: &repository.directory,
        path: &repository.path,
        algorithm: order.algorithm,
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
    let mut read = reader
        .content(on_disk, is_image, is_spelled_as_given, side.as_ref().ok())
        .await;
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

/// One read's git and file, in the repository the file belongs to.
struct Reader<'a> {
    git: &'a Path,
    directory: &'a Path,
    path: &'a str,
    algorithm: DiffAlgorithm,
}

impl Reader<'_> {
    /// `side` is `None` where git could not say what the file counts from.
    async fn content(
        &self,
        on_disk: FileOnDisk,
        is_image: bool,
        is_spelled_as_given: bool,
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
        match self.text(data, is_spelled_as_given, side).await {
            Ok(read) => read,
            Err(_) => FileRead::of(FileContent::Unreadable, is_gone),
        }
    }

    /// For a file still on disk whose rows cannot tell.
    async fn change_by_git(&self, side: &CommittedSide) -> Result<Option<ChangeKind>, GitRefusal> {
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
        match committed_bytes(self.git, self.directory, self.path, commit).await {
            Err(_) => CommittedImage::Unreadable,
            Ok(bytes) if on_disk == Some(bytes.as_slice()) => CommittedImage::SameAsOnDisk,
            Ok(bytes) if starts_as_text(&bytes) => CommittedImage::Absent,
            Ok(bytes) => CommittedImage::Bytes(ImageBytes(bytes)),
        }
    }

    async fn text(
        &self,
        data: Option<Vec<u8>>,
        is_spelled_as_given: bool,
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
                let marked = staged_marked(lines, patches.staged.as_deref(), encoding, side);
                if is_wholly_removed && !is_spelled_as_given {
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
        let encoding =
            decode(&patches.on_disk).map_or(text_decoding::TextEncoding::Utf8, |it| it.1);
        let content = match patch::parse(&patches.on_disk, encoding) {
            ParsedPatch::Binary => FileContent::Binary { bytes: size },
            ParsedPatch::Lines(lines) => FileContent::Text {
                lines: staged_marked(lines, patches.staged.as_deref(), encoding, side),
                marks_staging: side.marks_staging,
                has_mode_change: false,
            },
            ParsedPatch::ModeOnly | ParsedPatch::Unchanged => FileContent::Missing,
        };
        Ok(FileRead::of(content, true))
    }
}

fn starts_as_text(bytes: &[u8]) -> bool {
    let start = &bytes[..bytes.len().min(TEXT_START_LENGTH)];
    reads_as_text(start, start.len() < bytes.len()) || reads_as_older_text(start)
}

/// The rows, those the index holds marked staged where the side marks staging.
fn staged_marked(
    lines: Vec<DiffLine>,
    staged: Option<&[u8]>,
    encoding: text_decoding::TextEncoding,
    side: &CommittedSide,
) -> Vec<DiffLine> {
    let staged_lines = match (side.marks_staging, staged) {
        (true, Some(staged)) => match patch::parse(staged, encoding) {
            ParsedPatch::Lines(staged) => staged,
            _ => return lines,
        },
        _ => return lines,
    };
    marking_staged(lines, &staged_lines)
}
