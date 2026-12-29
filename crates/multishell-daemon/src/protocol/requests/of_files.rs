use std::path::PathBuf;

use multishell_git::FileListingOrder;
use serde::{Deserialize, Serialize};

use crate::file_reading::{DrawnImages, FileReadOrder};

/// What `request_answers::files` answers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FileRequest {
    ListFiles(ListFiles),
    ReadFolder(ReadFolder),
    OpenFile(OpenFile),
    OpenLink(OpenLink),
    ReadFile(ReadFile),
    IsFileGone(IsFileGone),
    ReadPageImage(ReadPageImage),
}

/// What the Files panel lists of a worktree.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ListFiles {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) worktree: PathBuf,
    pub(crate) order: FileListingOrder,
}

/// One level of a folder git ignores whole, `folder` relative to `worktree`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ReadFolder {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) worktree: PathBuf,
    pub(crate) folder: String,
}

/// What a click on a file opens it as, `path` relative to `worktree`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct OpenFile {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) worktree: PathBuf,
    pub(crate) path: String,
    pub(crate) drawn: DrawnImages,
}

/// What a path or `file:` URL clicked in a pane opens, a relative one looked
/// for from `directory`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct OpenLink {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) directory: PathBuf,
    pub(crate) link: String,
}

/// A file tab's file against its committed side.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ReadFile {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) worktree: PathBuf,
    pub(crate) path: String,
    pub(crate) order: FileReadOrder,
    pub(crate) drawn: DrawnImages,
    pub(crate) held_object: Option<String>,
}

/// Whether a hidden file tab's file is gone, cheaper than its whole read.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct IsFileGone {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) worktree: PathBuf,
    pub(crate) path: String,
}

/// An image a file's rendered page draws, `path` relative to `worktree`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ReadPageImage {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub(crate) worktree: PathBuf,
    pub(crate) path: String,
}
