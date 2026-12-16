//! The state a comment's card shows beside its lines, and what its remove
//! button is called there.

use multishell_core::model::review_comment::{ReviewComment, ReviewCommentState};

use crate::words::t;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ReviewChip {
    ToSend,
    /// Pending, its lines no longer reading as written.
    LinesChanged,
    Sent {
        agent_name: String,
    },
    Outdated,
}

/// Stale lines outrank waiting to be sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChipTone {
    ToSend,
    Stale,
    Sent,
}

impl ReviewChip {
    pub(crate) fn of(comment: &ReviewComment) -> ReviewChip {
        match comment.state() {
            ReviewCommentState::Pending {} if comment.has_changed_lines() => {
                ReviewChip::LinesChanged
            }
            ReviewCommentState::Pending {} => ReviewChip::ToSend,
            ReviewCommentState::Sent { agent_name, .. } => ReviewChip::Sent {
                agent_name: agent_name.clone(),
            },
            ReviewCommentState::Outdated { .. } => ReviewChip::Outdated,
        }
    }

    pub(crate) fn title(&self) -> String {
        match self {
            ReviewChip::ToSend => t!("review-chip-to-send"),
            ReviewChip::LinesChanged => t!("review-chip-lines-changed"),
            ReviewChip::Sent { agent_name } => {
                t!("review-chip-sent", agent = agent_name.as_str())
            }
            ReviewChip::Outdated => t!("review-chip-outdated"),
        }
    }

    pub(crate) fn tone(&self) -> ChipTone {
        match self {
            ReviewChip::ToSend => ChipTone::ToSend,
            ReviewChip::LinesChanged | ReviewChip::Outdated => ChipTone::Stale,
            ReviewChip::Sent { .. } => ChipTone::Sent,
        }
    }

    /// Lines that no longer read as the comment saw them show what it saw.
    pub(crate) fn shows_quote(&self) -> bool {
        self.tone() == ChipTone::Stale
    }
}

/// Delete for a comment not yet sent, Dismiss for one the agent has read.
pub(crate) fn remove_title(comment: &ReviewComment) -> String {
    if comment.is_pending() {
        t!("review-delete")
    } else {
        t!("review-dismiss")
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use multishell_core::model::review_comment::DiffSide;
    use multishell_core::model::settings::ChangeScope;

    use super::*;

    fn pending() -> ReviewComment {
        ReviewComment::new(
            "a.rs".to_owned(),
            DiffSide::OnDisk,
            ChangeScope::Modified,
            1..=1,
            vec!["one".to_owned()],
            "Guard it.".to_owned(),
        )
    }

    fn sent() -> ReviewComment {
        let mut comment = pending();
        comment.mark_sent("Codex", SystemTime::now());
        comment
    }

    fn with_lines_changed(mut comment: ReviewComment) -> ReviewComment {
        comment.note_lines_changed();
        comment
    }

    #[test]
    fn each_of_the_four_states_names_itself_and_only_stale_lines_show_their_quote() {
        let shown = |comment: &ReviewComment| {
            let chip = ReviewChip::of(comment);
            (chip.title(), remove_title(comment), chip.shows_quote())
        };
        let expected =
            |title: &str, remove: &str, quote| (title.to_owned(), remove.to_owned(), quote);

        assert_eq!(shown(&pending()), expected("To send", "Delete", false));
        assert_eq!(
            shown(&with_lines_changed(pending())),
            expected("Lines changed", "Delete", true)
        );
        assert_eq!(shown(&sent()), expected("Sent to Codex", "Dismiss", false));
        assert_eq!(
            shown(&with_lines_changed(sent())),
            expected("Outdated", "Dismiss", true)
        );
    }
}
