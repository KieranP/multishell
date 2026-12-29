//! A note on lines of a file, collected per worktree until sent to an agent;
//! see docs/design/files/review-comments.md.

use std::ops::RangeInclusive;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use super::settings::ChangeScope;
use crate::shared::id::uuid_id;
use crate::shared::seconds_since_2001;

/// How long the drops directory keeps a file, a sent comment's among them.
pub const DROPS_RETENTION: Duration = Duration::from_secs(7 * 24 * 60 * 60);

uuid_id!(
    /// A review comment.
    ReviewCommentId
);

/// Which text a comment's lines are numbered in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DiffSide {
    /// `HEAD` or the merge base: kept and removed lines.
    Committed,
    /// The file on disk: kept and added lines.
    OnDisk,
}

impl DiffSide {
    /// Whether lines chosen under `written` are in what `shown` reads: the file
    /// on disk always, the committed side only under the same scope.
    pub fn applies_under(self, written: ChangeScope, shown: ChangeScope) -> bool {
        self == DiffSide::OnDisk || written == shown
    }
}

// `Pending` has braces so that it is written as an empty object, as saved files hold it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ReviewCommentState {
    Pending {},
    Sent {
        agent_name: String,
        #[serde(with = "seconds_since_2001")]
        at: SystemTime,
    },
    /// Sent, and the agent has since changed the lines it is on.
    Outdated {
        agent_name: String,
        #[serde(with = "seconds_since_2001")]
        at: SystemTime,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewComment {
    pub id: ReviewCommentId,
    /// Relative to the worktree, as a file tab's is.
    pub path: String,
    /// Never mixed: a range starting on removed lines stays on the committed side.
    pub side: DiffSide,
    /// What the committed side was when written, its text differing between scopes.
    pub scope: ChangeScope,
    /// The lines' text when written, which re-anchoring searches for.
    pub quote: Vec<String>,
    #[serde(with = "line_range")]
    lines: RangeInclusive<u32>,
    text: String,
    state: ReviewCommentState,
    has_changed_lines: bool,
}

impl ReviewComment {
    pub fn new(
        path: String,
        side: DiffSide,
        scope: ChangeScope,
        lines: RangeInclusive<u32>,
        quote: Vec<String>,
        text: String,
    ) -> ReviewComment {
        ReviewComment {
            id: ReviewCommentId::new(),
            path,
            side,
            scope,
            quote,
            lines,
            text,
            state: ReviewCommentState::Pending {},
            has_changed_lines: false,
        }
    }

    /// Numbered on its side, moved as the lines move.
    pub fn lines(&self) -> &RangeInclusive<u32> {
        &self.lines
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn state(&self) -> &ReviewCommentState {
        &self.state
    }

    /// Its lines no longer read as its quote; a sent comment's did not when sent.
    pub fn has_changed_lines(&self) -> bool {
        self.has_changed_lines
    }

    pub fn is_pending(&self) -> bool {
        matches!(self.state, ReviewCommentState::Pending {})
    }

    /// Only while pending: a sent comment is what the agent read.
    pub fn edit(&mut self, text: String) {
        if self.is_pending() {
            self.text = text;
        }
    }

    pub fn mark_sent(&mut self, agent_name: &str, at: SystemTime) {
        if self.is_pending() {
            self.state = ReviewCommentState::Sent {
                agent_name: agent_name.to_owned(),
                at,
            };
        }
    }

    /// Its quote found at `lines`, so an outdated one reads as it was sent again.
    pub fn anchor(&mut self, lines: RangeInclusive<u32>) {
        self.lines = lines;
        self.has_changed_lines = false;
        if let ReviewCommentState::Outdated { agent_name, at } = &self.state {
            self.state = ReviewCommentState::Sent {
                agent_name: agent_name.clone(),
                at: *at,
            };
        }
    }

    /// Its quote found nowhere. Its lines stay for the next read to search
    /// near, and one sent with its lines already changed stays sent.
    pub fn note_lines_changed(&mut self) {
        match &self.state {
            ReviewCommentState::Pending {} => self.has_changed_lines = true,
            ReviewCommentState::Sent { agent_name, at } if !self.has_changed_lines => {
                self.state = ReviewCommentState::Outdated {
                    agent_name: agent_name.clone(),
                    at: *at,
                };
            }
            ReviewCommentState::Sent { .. } | ReviewCommentState::Outdated { .. } => {}
        }
    }

    /// Sent so long ago that the drops sweep has removed the file it went in.
    pub fn outlives_its_sent_file(&self, now: SystemTime) -> bool {
        match &self.state {
            ReviewCommentState::Pending {} => false,
            ReviewCommentState::Sent { at, .. } | ReviewCommentState::Outdated { at, .. } => now
                .duration_since(*at)
                .is_ok_and(|age| age > DROPS_RETENTION),
        }
    }

    /// Its lines are in what `scope` reads.
    pub fn applies_under(&self, scope: ChangeScope) -> bool {
        self.side.applies_under(self.scope, scope)
    }
}

/// A range written as its two bounds in an array. Bounds out of order are refused, as a
/// `RangeInclusive` of them would hold no line.
mod line_range {
    use std::ops::RangeInclusive;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub(super) fn serialize<S: Serializer>(
        lines: &RangeInclusive<u32>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        (lines.start(), lines.end()).serialize(serializer)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<RangeInclusive<u32>, D::Error> {
        let (first, last) = <(u32, u32)>::deserialize(deserializer)?;
        if first > last {
            let message = format!("lines {first} to {last} are out of order");
            return Err(serde::de::Error::custom(message));
        }
        Ok(first..=last)
    }
}

#[cfg(test)]
mod tests {
    use std::time::UNIX_EPOCH;

    use super::*;

    const WEEK: Duration = Duration::from_secs(604_800);

    fn sent_at() -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_000_000_000)
    }

    fn pending(side: DiffSide) -> ReviewComment {
        ReviewComment::new(
            "a.rs".to_owned(),
            side,
            ChangeScope::Modified,
            3..=4,
            vec!["one".to_owned(), "two".to_owned()],
            "Guard it.".to_owned(),
        )
    }

    fn sent() -> ReviewComment {
        let mut comment = pending(DiffSide::OnDisk);
        comment.mark_sent("Codex", sent_at());
        comment
    }

    fn is_outdated(comment: &ReviewComment) -> bool {
        matches!(comment.state(), ReviewCommentState::Outdated { .. })
    }

    #[test]
    fn a_sent_comment_is_neither_edited_nor_sent_again() {
        let mut comment = sent();
        let before = comment.clone();

        comment.edit("Other".to_owned());
        comment.mark_sent("Claude Code", sent_at() + WEEK);

        assert_eq!(comment, before);
    }

    #[test]
    fn a_sent_comment_is_outdated_once_its_lines_change_and_sent_again_once_found() {
        let mut comment = sent();

        comment.note_lines_changed();
        assert!(is_outdated(&comment));
        assert_eq!(*comment.lines(), 3..=4);

        comment.anchor(9..=10);
        assert_eq!(comment.state(), sent().state());
        assert_eq!(*comment.lines(), 9..=10);
    }

    #[test]
    fn a_pending_comment_with_changed_lines_stays_sent_once_sent() {
        let mut comment = pending(DiffSide::OnDisk);
        comment.note_lines_changed();
        assert!(comment.is_pending() && comment.has_changed_lines());

        comment.mark_sent("Codex", sent_at());
        comment.note_lines_changed();

        assert!(!is_outdated(&comment) && !comment.is_pending());
    }

    #[test]
    fn a_comment_sent_with_changed_lines_is_outdated_once_its_quote_was_found_and_then_changed() {
        let mut comment = pending(DiffSide::OnDisk);
        comment.note_lines_changed();
        comment.mark_sent("Codex", sent_at());

        comment.anchor(1..=2);
        assert!(!is_outdated(&comment));
        comment.note_lines_changed();

        assert!(is_outdated(&comment));
    }

    #[test]
    fn a_sent_comment_outlives_its_file_past_a_week_and_a_pending_one_never_does() {
        let mut outdated = sent();
        outdated.note_lines_changed();
        let past_a_week = sent_at() + WEEK + Duration::from_secs(1);

        assert!(!sent().outlives_its_sent_file(sent_at() + WEEK));
        assert!(sent().outlives_its_sent_file(past_a_week));
        assert!(outdated.outlives_its_sent_file(past_a_week));
        assert!(!sent().outlives_its_sent_file(UNIX_EPOCH));
        assert!(!pending(DiffSide::OnDisk).outlives_its_sent_file(past_a_week));
    }

    #[test]
    fn a_comment_on_committed_lines_applies_only_under_the_scope_it_was_written_in() {
        assert!(pending(DiffSide::OnDisk).applies_under(ChangeScope::Branch));
        assert!(pending(DiffSide::Committed).applies_under(ChangeScope::Modified));
        assert!(!pending(DiffSide::Committed).applies_under(ChangeScope::Branch));
    }
}
