//! A worktree's comments as its Review page lists them: by file, each file's in
//! line order.

use std::collections::BTreeMap;

use multishell_core::model::review_comment::{DiffSide, ReviewComment};
use multishell_core::model::settings::ChangeScope;

use crate::words::t;

#[derive(Debug, PartialEq)]
pub(crate) struct ReviewGroup {
    pub(crate) path: String,
    pub(crate) comments: Vec<ReviewComment>,
}

impl ReviewGroup {
    /// Those waiting, else all of them; a single comment says nothing its row does not.
    pub(crate) fn count_text(&self) -> Option<String> {
        let count = self.comments.len();
        if count < 2 {
            return None;
        }
        let pending = self.comments.iter().filter(|it| it.is_pending()).count();
        Some(match pending {
            0 => t!("review-comment-count", count = count),
            pending => t!("handoff-to-send-count", count = pending),
        })
    }
}

/// In path order, a removed line's comment before the one on the line that
/// took its number.
pub(crate) fn review_groups(comments: &[ReviewComment]) -> Vec<ReviewGroup> {
    let mut by_path: BTreeMap<&str, Vec<ReviewComment>> = BTreeMap::new();
    for comment in comments {
        let in_file = by_path.entry(&comment.path).or_default();
        in_file.push(comment.clone());
    }
    by_path
        .into_iter()
        .map(|(path, mut comments)| {
            comments.sort_by_key(|it| (*it.lines().start(), it.side == DiffSide::OnDisk));
            ReviewGroup {
                path: path.to_owned(),
                comments,
            }
        })
        .collect()
}

/// The scope a comment shows under, where that is not the one shown: its card
/// is in no tab until the scope is changed.
pub(crate) fn scope_note(comment: &ReviewComment, shown: ChangeScope) -> Option<String> {
    (!comment.applies_under(shown)).then(|| match comment.scope {
        ChangeScope::Branch => t!("review-scope-branch"),
        ChangeScope::Modified => t!("review-scope-modified"),
    })
}

pub(crate) fn offers_clear_sent(comments: &[ReviewComment]) -> bool {
    comments.iter().any(|comment| !comment.is_pending())
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use super::*;

    fn comment(path: &str, side: DiffSide, line: u32) -> ReviewComment {
        ReviewComment::new(
            path.to_owned(),
            side,
            ChangeScope::Branch,
            line..=line,
            vec!["one".to_owned()],
            "Guard it.".to_owned(),
        )
    }

    fn sent(mut comment: ReviewComment) -> ReviewComment {
        comment.mark_sent("Codex", SystemTime::now());
        comment
    }

    #[test]
    fn files_go_by_path_and_their_comments_by_line_a_removed_line_first() {
        let comments = [
            comment("b.rs", DiffSide::OnDisk, 9),
            comment("a.rs", DiffSide::OnDisk, 12),
            comment("b.rs", DiffSide::OnDisk, 3),
            comment("b.rs", DiffSide::Committed, 9),
        ];

        let listed: Vec<(String, Vec<(u32, DiffSide)>)> = review_groups(&comments)
            .into_iter()
            .map(|group| {
                let comments = group.comments.iter();
                let lines = comments.map(|it| (*it.lines().start(), it.side)).collect();
                (group.path, lines)
            })
            .collect();

        let on_disk = DiffSide::OnDisk;
        assert_eq!(
            listed,
            [
                ("a.rs".to_owned(), vec![(12, on_disk)]),
                (
                    "b.rs".to_owned(),
                    vec![(3, on_disk), (9, DiffSide::Committed), (9, on_disk)]
                ),
            ]
        );
    }

    #[test]
    fn a_file_counts_its_comments_to_send_then_all_and_says_nothing_of_one() {
        let one = comment("a.rs", DiffSide::OnDisk, 1);
        let count_text = |comments: Vec<ReviewComment>| {
            let groups = review_groups(&comments);
            groups.first().and_then(ReviewGroup::count_text)
        };

        assert_eq!(count_text(vec![one.clone()]), None);
        assert_eq!(
            count_text(vec![one.clone(), sent(one.clone())]).as_deref(),
            Some("1 to send")
        );
        assert_eq!(
            count_text(vec![sent(one.clone()), sent(one)]).as_deref(),
            Some("2 comments")
        );
    }

    #[test]
    fn only_a_removed_lines_comment_made_under_the_other_scope_names_its_scope() {
        let removed = comment("a.rs", DiffSide::Committed, 1);
        let on_disk = comment("a.rs", DiffSide::OnDisk, 1);

        assert_eq!(
            scope_note(&removed, ChangeScope::Modified).as_deref(),
            Some("(Branch)")
        );
        assert_eq!(scope_note(&removed, ChangeScope::Branch), None);
        assert_eq!(scope_note(&on_disk, ChangeScope::Modified), None);
    }

    #[test]
    fn clear_sent_is_offered_once_a_comment_is_sent() {
        let one = comment("a.rs", DiffSide::OnDisk, 1);

        assert!(!offers_clear_sent(std::slice::from_ref(&one)));
        assert!(offers_clear_sent(&[one.clone(), sent(one)]));
    }
}
