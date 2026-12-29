//! A worktree's status as its git badge and its tooltip word it. See
//! docs/design/worktrees/line-count-badge.md.

use multishell_git::WorktreeStatus;

use super::line_counts::{LineCounts, line_count_words};
use crate::words::t;

/// How much of the counts a row has room for, widest first: the file count
/// goes first, then the arrows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GitBadgeForm {
    Full,
    WithoutFiles,
    Essentials,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GitBadgePart {
    Insertions,
    Deletions,
    UnscoredFiles,
    Ahead,
    Behind,
}

/// The counts as drawn, each part in its own colour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GitBadge(pub(crate) Vec<(GitBadgePart, String)>);

impl GitBadge {
    /// `None` for a clean row in sync, which shows nothing.
    pub(crate) fn of(status: &WorktreeStatus, form: GitBadgeForm) -> Option<GitBadge> {
        if status.is_clean_and_in_sync() {
            return None;
        }
        let mut parts = Vec::new();
        if status.is_dirty() {
            let (insertions, deletions) =
                line_count_words(LineCounts::new(status.insertions, status.deletions));
            parts.push((GitBadgePart::Insertions, insertions));
            parts.push((GitBadgePart::Deletions, deletions));
        }
        if form == GitBadgeForm::Full && status.unscored_files > 0 {
            let files = status.unscored_files;
            parts.push((
                GitBadgePart::UnscoredFiles,
                t!("status-unscored-badge", count = files),
            ));
        }
        // A badge that is only arrows keeps them, or there would be no badge.
        if form != GitBadgeForm::Essentials || !status.is_dirty() {
            if status.ahead > 0 {
                parts.push((
                    GitBadgePart::Ahead,
                    t!("status-ahead", count = status.ahead),
                ));
            }
            if status.behind > 0 {
                parts.push((
                    GitBadgePart::Behind,
                    t!("status-behind", count = status.behind),
                ));
            }
        }
        Some(GitBadge(parts))
    }
}

/// Every count in words, as `worktrees show` prints it: `+4 −2 · 1 modified`.
pub(crate) fn status_summary(status: &WorktreeStatus) -> String {
    let mut parts = Vec::new();
    if status.is_dirty() {
        let (insertions, deletions) = (status.insertions, status.deletions);
        parts.push(t!(
            "status-lines",
            insertions = insertions,
            deletions = deletions
        ));
    }
    let counts = [
        (
            status.unscored_files,
            t!("status-unscored", count = status.unscored_files),
        ),
        (status.staged, t!("status-staged", count = status.staged)),
        (
            status.unstaged,
            t!("status-modified", count = status.unstaged),
        ),
        (
            status.untracked,
            t!("status-untracked", count = status.untracked),
        ),
        (
            status.conflicted,
            t!("status-conflicted", count = status.conflicted),
        ),
        (status.ahead, t!("status-ahead", count = status.ahead)),
        (status.behind, t!("status-behind", count = status.behind)),
    ];
    parts.extend(
        counts
            .into_iter()
            .filter(|(count, _)| *count > 0)
            .map(|(_, text)| text),
    );
    if parts.is_empty() {
        return t!("status-clean");
    }
    parts.join(" · ")
}

/// For where a clean row in sync says nothing.
pub(crate) fn summary_unless_clean_and_in_sync(status: &WorktreeStatus) -> Option<String> {
    (!status.is_clean_and_in_sync()).then(|| status_summary(status))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(
        insertions: usize,
        deletions: usize,
        unscored: usize,
        ahead: usize,
    ) -> WorktreeStatus {
        WorktreeStatus {
            changed_files: usize::from(insertions + deletions + unscored > 0),
            insertions,
            deletions,
            unscored_files: unscored,
            ahead,
            ..WorktreeStatus::default()
        }
    }

    fn texts(badge: Option<GitBadge>) -> Vec<String> {
        badge
            .map(|it| it.0.into_iter().map(|(_, text)| text).collect())
            .unwrap_or_default()
    }

    #[test]
    fn a_dirty_row_shows_its_lines_files_and_arrows_and_a_clean_one_in_sync_nothing() {
        let dirty = status(16, 10, 2, 3);
        assert_eq!(
            texts(GitBadge::of(&dirty, GitBadgeForm::Full)),
            ["+16", "−10", "~2", "↑3"]
        );
        assert_eq!(
            GitBadge::of(&WorktreeStatus::default(), GitBadgeForm::Full),
            None
        );
    }

    #[test]
    fn a_badge_out_of_room_drops_its_file_count_then_its_arrows() {
        let dirty = status(1, 1, 2, 3);
        assert_eq!(
            texts(GitBadge::of(&dirty, GitBadgeForm::WithoutFiles)),
            ["+1", "−1", "↑3"]
        );
        assert_eq!(
            texts(GitBadge::of(&dirty, GitBadgeForm::Essentials)),
            ["+1", "−1"]
        );
    }

    #[test]
    fn a_badge_that_is_only_arrows_keeps_them() {
        let ahead_only = status(0, 0, 0, 2);
        assert_eq!(
            texts(GitBadge::of(&ahead_only, GitBadgeForm::Essentials)),
            ["↑2"]
        );
    }

    #[test]
    fn the_summary_names_every_count_and_a_clean_tree_says_so() {
        let mixed = WorktreeStatus {
            changed_files: 3,
            insertions: 4,
            deletions: 2,
            unscored_files: 1,
            unstaged: 1,
            untracked: 2,
            ahead: 1,
            ..WorktreeStatus::default()
        };
        assert_eq!(
            status_summary(&mixed),
            "+4 −2 · 1 file with no lines to count · 1 modified · 2 untracked · ↑1"
        );
        assert_eq!(status_summary(&WorktreeStatus::default()), "Clean");
    }
}
