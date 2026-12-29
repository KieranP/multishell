//! What a file tab's read answers with, as it crosses to the app.

use multishell_git::ChangeKind;
use serde::{Deserialize, Serialize};

use super::patch::DiffLine;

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
    SameAsOnDisk { object: String },
    /// The object the asker said it holds, neither read nor sent again.
    AsHeld,
    /// `object` is git's id for the bytes, to say they are held in a later read.
    Bytes { object: String, bytes: ImageBytes },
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
    pub(super) fn of(content: FileContent, is_file_gone: bool) -> FileRead {
        FileRead {
            content,
            is_file_gone,
            change: None,
        }
    }
}
