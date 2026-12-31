//! Reading a file of the app's own state as JSON, and why one gave no value.

use std::path::Path;
use std::{fs, io};

use serde::de::DeserializeOwned;

use crate::shared::json::read_hand_edited;
use crate::shared::system_words::system_words;

/// The read is among them as the decode is: a file that will not open is as much in the way of a
/// save.
#[derive(Debug, thiserror::Error)]
pub enum ReadFailure {
    #[error("could not be read: {}", system_words(.0))]
    Read(#[from] io::Error),
    #[error("could not be decoded: {0}")]
    Decode(#[from] serde_json::Error),
}

pub(super) fn read_state<T: DeserializeOwned>(path: &Path) -> Result<T, ReadFailure> {
    let bytes = fs::read(path)?;
    Ok(read_hand_edited(&bytes)?)
}
