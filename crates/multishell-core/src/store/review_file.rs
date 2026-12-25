//! One worktree's review comments as JSON, apart from the state file; see
//! docs/design/files/review-comments.md.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::broken_file_backup::backup_path;
use super::save_order::{SaveOrder, SaveTicket};
use super::state_file::ReadFailure;
use crate::file_write::write_atomically_creating_directory;
use crate::model::review_comment::ReviewComment;
use crate::model::worktree::WorktreeId;
use crate::on_disk::is_known_absent;
use crate::shared::decoding::lossy;
use crate::shared::hex_digest::sha256_hex;
use crate::shared::json::{file_bytes, read_hand_edited};
use crate::shared::platform::saved_path_text;
use crate::shared::system_words::system_words;

#[derive(Serialize)]
struct Written<'a> {
    worktree: &'a str,
    comments: &'a [ReviewComment],
}

/// Lossy, so a comment this build cannot read costs that comment alone.
#[derive(Deserialize)]
struct Read {
    worktree: WorktreeId,
    #[serde(default, deserialize_with = "lossy")]
    comments: Vec<ReviewComment>,
}

/// A review file that would not read; `backup` is `None` where it could not
/// be moved aside and stays at `path`.
#[derive(Debug, thiserror::Error)]
#[error("the review file {} {failure}", path.display())]
pub struct UnreadableReviewFile {
    pub path: PathBuf,
    pub backup: Option<PathBuf>,
    pub failure: ReadFailure,
}

#[derive(Debug, thiserror::Error)]
pub enum ReviewSaveError {
    #[error("the review comments could not be encoded: {0}")]
    Encode(#[from] serde_json::Error),
    #[error("{} could not be written: {}", path.display(), system_words(error))]
    Write { path: PathBuf, error: io::Error },
}

#[derive(Debug)]
pub struct ReviewFile {
    worktree: WorktreeId,
    /// The worktree's path as saved, which names the file and is in it.
    worktree_text: String,
    path: PathBuf,
    order: SaveOrder,
}

impl ReviewFile {
    /// Named by a digest of the worktree's path, which may be longer than a
    /// file name allows.
    pub fn new(worktree: &WorktreeId, directory: &Path) -> ReviewFile {
        let worktree_text = saved_path_text(&worktree.to_string_lossy());
        let name = format!("{}.json", sha256_hex(worktree_text.as_bytes()));
        ReviewFile {
            worktree: worktree.clone(),
            worktree_text,
            path: directory.join(name),
            order: SaveOrder::default(),
        }
    }

    /// All but a known absence, so a folder that cannot be searched counts; it
    /// may hold nothing this build can read.
    pub fn may_be_on_disk(&self) -> bool {
        !is_known_absent(&self.path)
    }

    /// A change was issued that no write has landed, so the file may be behind.
    pub fn has_unsaved_changes(&self) -> bool {
        self.order.has_unlanded_ticket()
    }

    /// A file that will not read or decode is moved aside, so the next save
    /// cannot write over what the user wrote. Another worktree's reads as none.
    pub fn load(&self) -> Result<Vec<ReviewComment>, UnreadableReviewFile> {
        if !self.may_be_on_disk() {
            return Ok(Vec::new());
        }
        match self.read() {
            Ok(read) if read.worktree == self.worktree => Ok(read.comments),
            Ok(_) => Ok(Vec::new()),
            Err(failure) => {
                let backup = backup_path(&self.path);
                let is_moved = fs::rename(&self.path, &backup).is_ok();
                Err(UnreadableReviewFile {
                    path: self.path.clone(),
                    backup: is_moved.then_some(backup),
                    failure,
                })
            }
        }
    }

    fn read(&self) -> Result<Read, ReadFailure> {
        let bytes = fs::read(&self.path)?;
        Ok(read_hand_edited(&bytes)?)
    }

    pub fn issue_ticket(&self) -> SaveTicket {
        self.order.issue()
    }

    /// No comments removes the file. A ticket older than the last landed
    /// writes nothing.
    pub fn save(
        &self,
        comments: &[ReviewComment],
        ticket: &SaveTicket,
    ) -> Result<(), ReviewSaveError> {
        let bytes = match comments {
            [] => None,
            comments => Some(file_bytes(&Written {
                worktree: &self.worktree_text,
                comments,
            })?),
        };
        self.order
            .land(ticket, || match &bytes {
                Some(bytes) => write_atomically_creating_directory(&self.path, bytes),
                None if self.may_be_on_disk() => fs::remove_file(&self.path),
                None => Ok(()),
            })
            .map(drop)
            .map_err(|error| ReviewSaveError::Write {
                path: self.path.clone(),
                error,
            })
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use multishell_test_support::scratch::{scratch_dir, set_mode};
    use tempfile::TempDir;

    use super::*;
    use crate::model::review_comment::{DiffSide, ReviewCommentState};
    use crate::model::settings::ChangeScope;

    const WORKTREE: &str = "/repos/demo/feature";
    const SAVED_REVIEW: &[u8] = include_bytes!("fixtures/review-in-every-state.json");

    fn comment(text: &str) -> ReviewComment {
        ReviewComment::new(
            "src/app.rs".to_owned(),
            DiffSide::OnDisk,
            ChangeScope::Modified,
            3..=4,
            vec!["let a = 1".to_owned()],
            text.to_owned(),
        )
    }

    fn review_file(worktree: &str, directory: &TempDir) -> ReviewFile {
        ReviewFile::new(&WorktreeId::new(worktree), directory.path())
    }

    fn file_holding(text: &str) -> (TempDir, ReviewFile) {
        let directory = scratch_dir("reviews");
        let file = review_file(WORKTREE, &directory);
        fs::write(&file.path, text).unwrap();
        (directory, file)
    }

    fn names_in(directory: &TempDir) -> Vec<String> {
        fs::read_dir(directory.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect()
    }

    #[test]
    fn a_saved_review_file_saves_back_byte_for_byte() {
        let directory = scratch_dir("reviews");
        let name = "a84ce55e91062e9db853ecd352929b52f4e4c4debc9395f61b6af2c317f60968.json";
        fs::write(directory.path().join(name), SAVED_REVIEW).unwrap();
        let file = review_file(WORKTREE, &directory);

        let comments = file.load().unwrap();
        file.save(&comments, &file.issue_ticket()).unwrap();

        assert_eq!(comments.len(), 3);
        assert_eq!(comments[0].text(), "Guard it.\nCaf\u{e9}");
        assert!(comments[0].has_changed_lines());
        assert!(matches!(
            comments[1].state(),
            ReviewCommentState::Sent { agent_name, .. } if agent_name == "Claude Code"
        ));
        assert_eq!(*comments[2].lines(), 12..=30);
        assert_eq!(names_in(&directory), [name]);
        let written = fs::read(directory.path().join(name)).unwrap();
        assert_eq!(
            String::from_utf8(written).unwrap(),
            String::from_utf8(SAVED_REVIEW.to_vec()).unwrap()
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn an_accented_worktrees_file_is_named_by_its_decomposed_path() {
        let directory = scratch_dir("reviews");
        let composed = review_file("/repos/caf\u{e9}", &directory);
        let decomposed_digest = sha256_hex("/repos/cafe\u{301}".as_bytes());
        assert_eq!(
            composed.path,
            directory.path().join(format!("{decomposed_digest}.json"))
        );

        composed
            .save(&[comment("a")], &composed.issue_ticket())
            .unwrap();

        assert_eq!(composed.load().unwrap().len(), 1);
        let written = fs::read_to_string(&composed.path).unwrap();
        assert!(written.contains("/repos/cafe\u{301}"), "{written}");
    }

    #[test]
    fn each_worktree_reads_only_its_own_file_and_anothers_under_its_name_as_none() {
        let directory = scratch_dir("reviews");
        let file = review_file(WORKTREE, &directory);
        file.save(&[comment("a")], &file.issue_ticket()).unwrap();
        let other = review_file("/repos/demo/other", &directory);
        assert_eq!(other.load().unwrap(), []);

        fs::copy(&file.path, &other.path).unwrap();

        assert_eq!(other.load().unwrap(), []);
        assert!(other.may_be_on_disk());
    }

    #[test]
    fn saving_no_comments_removes_the_file_and_an_older_save_does_not_bring_it_back() {
        let directory = scratch_dir("reviews");
        let file = review_file(WORKTREE, &directory);
        let older = file.issue_ticket();
        file.save(&[comment("a")], &file.issue_ticket()).unwrap();

        file.save(&[], &file.issue_ticket()).unwrap();
        file.save(&[comment("late")], &older).unwrap();

        assert!(names_in(&directory).is_empty());
        file.save(&[], &file.issue_ticket()).unwrap();
        assert!(!file.has_unsaved_changes());
    }

    #[test]
    fn a_comment_this_build_cannot_read_costs_that_comment_alone() {
        let saved = String::from_utf8(SAVED_REVIEW.to_vec()).unwrap();
        for (from, to) in [
            ("\"pending\" : {", "\"archived\" : {"),
            ("        3,\n        4", "        4,\n        3"),
        ] {
            assert!(saved.contains(from));
            let (_directory, file) = file_holding(&saved.replacen(from, to, 1));
            let comments = file.load().unwrap();
            let texts: Vec<&str> = comments.iter().map(ReviewComment::text).collect();
            assert_eq!(texts, ["Sent one", "Old"], "{to}");
        }
    }

    #[test]
    fn a_file_edited_by_hand_to_open_with_a_byte_order_mark_still_loads() {
        let saved = String::from_utf8(SAVED_REVIEW.to_vec()).unwrap();
        let (_directory, file) = file_holding(&format!("\u{feff}{saved}"));

        assert_eq!(file.load().unwrap().len(), 3);
    }

    #[test]
    fn each_file_that_will_not_decode_is_set_aside_beside_the_last_and_frees_its_path() {
        let (directory, file) = file_holding("not json");

        for count in 1..=2 {
            fs::write(&file.path, "not json").unwrap();
            let unreadable = file.load().unwrap_err();
            assert_eq!(
                fs::read_to_string(unreadable.backup.unwrap()).unwrap(),
                "not json"
            );
            assert!(!file.may_be_on_disk());
            assert_eq!(names_in(&directory).len(), count);
        }
    }

    #[test]
    fn a_file_that_cannot_be_opened_is_set_aside() {
        let (_directory, file) = file_holding("{}");
        set_mode(&file.path, 0o000);

        assert!(file.load().unwrap_err().backup.is_some());
    }

    #[test]
    fn comments_in_a_folder_that_cannot_be_opened_are_unreadable_and_stay() {
        let (directory, file) = file_holding("{}");
        let aside = directory.path().with_extension("aside");
        fs::rename(directory.path(), &aside).unwrap();
        std::os::unix::fs::symlink(directory.path(), directory.path()).unwrap();
        let loaded = file.load();
        let may_be_on_disk = file.may_be_on_disk();
        fs::remove_file(directory.path()).unwrap();
        fs::rename(&aside, directory.path()).unwrap();

        assert!(loaded.unwrap_err().backup.is_none());
        assert!(may_be_on_disk);
        assert_eq!(fs::read_to_string(&file.path).unwrap(), "{}");
    }

    #[test]
    fn a_save_that_fails_leaves_the_change_unsaved() {
        let directory = scratch_dir("reviews");
        let blocked = directory.path().join("blocked");
        fs::write(&blocked, "a file, not a folder").unwrap();
        let file = ReviewFile::new(&WorktreeId::new(WORKTREE), &blocked);
        let mut sent = comment("a");
        sent.mark_sent("Codex", SystemTime::now());

        assert!(file.save(&[sent], &file.issue_ticket()).is_err());

        assert!(file.has_unsaved_changes());
    }
}
