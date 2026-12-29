//! What a click on a worktree's file opens it as.

use std::path::{Path, PathBuf};

use multishell_git::committed_side::{object_bytes, stored_copy};
use multishell_git::is_left_off_disk;
use serde::{Deserialize, Serialize};

use super::TEXT_SIZE_LIMIT;
use super::file_rules::{
    DrawnImages, file_start, opens_as_text, opens_in_default_application, text_start,
};
use super::on_disk::{RepositoryLocation, path_within_worktree};
use crate::blocking_work::on_blocking_thread;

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
    /// Not text, gone with no copy in git, left off disk by a sparse checkout, or behind a link
    /// leading out.
    Refused,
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
        let path = path_within_worktree(&clicked_owned, &worktree_owned)?;
        let full = worktree_owned.join(&path);
        let start = file_start(&full);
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
        return match opens_as_text(&path, &start.bytes, start.is_cut) {
            true => FileOpening::Text { path },
            false => FileOpening::Refused,
        };
    }
    let repository = RepositoryLocation::innermost(&path, worktree);
    let (directory, inner) = (&repository.directory, repository.path.as_str());
    let (copy, is_left_off_disk) = tokio::join!(
        stored_copy(git, directory, inner),
        is_left_off_disk(git, directory, inner)
    );
    let Some(copy) = copy.filter(|_| !is_left_off_disk) else {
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
    let (start, is_cut) = text_start(&bytes);
    match opens_as_text(&path, start, is_cut) {
        true => FileOpening::Text { path },
        false => FileOpening::Refused,
    }
}
