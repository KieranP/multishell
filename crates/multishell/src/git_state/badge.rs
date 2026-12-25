//! What a worktree row shows of its git state, and how much of it a crowded row keeps. See
//! docs/design/worktrees/line-count-badge.md and merged-branch.md.

use multishell_core::model::worktree::Worktree;
use multishell_git::{MergeEvidence, MergeState, WorktreeStatus};
use multishell_platform::grouping_separator;

use crate::words::t;

/// Counts from this many digits are grouped, where `+16621` was hard to
/// read; below it `+1,204` reads no easier.
const GROUPED_FROM: usize = 10_000;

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
            let (insertions, deletions) = line_count_words(status.insertions, status.deletions);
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

/// `+16,621` and `−10`, as a badge words a change's lines.
pub(crate) fn line_count_words(insertions: usize, deletions: usize) -> (String, String) {
    let separator = grouping_separator();
    let insertions = line_count_text(insertions, separator);
    let deletions = line_count_text(deletions, separator);
    (
        t!("status-insertions", count = insertions),
        t!("status-deletions", count = deletions),
    )
}

/// `16,621` from five digits, plain below, grouped by the user's `separator`.
fn line_count_text(count: usize, separator: &str) -> String {
    let digits = count.to_string();
    if count < GROUPED_FROM {
        return digits;
    }
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push_str(separator);
        }
        grouped.push(digit);
    }
    grouped
}

/// What a crowded row keeps of its badges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RowBadgeFit {
    pub(crate) shows_count: bool,
    /// The pull request's and the CI run's glyphs.
    pub(crate) shows_services: bool,
    /// `None` drops the lock, the merged glyph and the counts.
    pub(crate) git: Option<GitBadgeForm>,
}

const EVERY_BADGE: RowBadgeFit = RowBadgeFit {
    shows_count: true,
    shows_services: true,
    git: Some(GitBadgeForm::Full),
};
const GIT_ALONE: RowBadgeFit = RowBadgeFit {
    shows_count: false,
    shows_services: false,
    git: Some(GitBadgeForm::Full),
};

/// Widest first: the terminal count goes whole, then the services' glyphs,
/// then the counts narrow, then all git state goes. The name truncates before any of it.
const ROW_BADGE_FITS: [RowBadgeFit; 6] = [
    EVERY_BADGE,
    RowBadgeFit {
        shows_count: false,
        ..EVERY_BADGE
    },
    GIT_ALONE,
    RowBadgeFit {
        git: Some(GitBadgeForm::WithoutFiles),
        ..GIT_ALONE
    },
    RowBadgeFit {
        git: Some(GitBadgeForm::Essentials),
        ..GIT_ALONE
    },
    RowBadgeFit {
        git: None,
        ..GIT_ALONE
    },
];

/// The widest fit whose badges take no more than `room`, the narrowest where
/// none does, and the width its badges take.
pub(crate) fn row_badge_fit(
    room: f32,
    width_of: impl Fn(RowBadgeFit) -> f32,
) -> (RowBadgeFit, f32) {
    let mut fitted = (ROW_BADGE_FITS[0], 0.0);
    for fit in ROW_BADGE_FITS {
        fitted = (fit, width_of(fit));
        if fitted.1 <= room {
            break;
        }
    }
    fitted
}

/// Never on the trunk, a bare repository, a detached head or the main worktree.
pub(crate) fn merge_badge_applies(worktree: &Worktree, default_branch: Option<&str>) -> bool {
    !worktree.is_bare
        && !worktree.is_primary
        && worktree
            .branch
            .as_deref()
            .is_some_and(|branch| Some(branch) != default_branch)
}

/// Uncommitted work, or commits its upstream lacks, hide the glyph: removing
/// the worktree would lose them.
pub(crate) fn shows_merged_badge(
    state: Option<&MergeState>,
    status: Option<&WorktreeStatus>,
) -> bool {
    if !matches!(state, Some(MergeState::Merged { .. })) {
        return false;
    }
    status
        .is_none_or(|status| !status.is_dirty() && (status.upstream.is_none() || status.ahead == 0))
}

/// Proof rather than inference: only this leads the removal dialog with
/// deleting the branch.
pub(crate) fn is_certainly_merged(state: Option<&MergeState>) -> bool {
    matches!(state, Some(MergeState::Merged { evidence, .. }) if *evidence != MergeEvidence::UpstreamGone)
}

/// Where a branch landed, as its row is read out; `None` for one that has not.
pub(crate) fn merged_summary(state: Option<&MergeState>) -> Option<String> {
    let Some(MergeState::Merged { evidence, into }) = state else {
        return None;
    };
    Some(match evidence {
        MergeEvidence::Ancestor => t!("merged-into", into = into.clone()),
        MergeEvidence::PatchEquivalent => t!("merged-into-rebased", into = into.clone()),
        MergeEvidence::PullRequest { number } => t!(
            "merged-into-pull-request",
            into = into.clone(),
            number = number.to_string()
        ),
        MergeEvidence::UpstreamGone => t!("merged-upstream-gone"),
    })
}

/// The merged glyph's words: its summary, and whether that is proof enough to
/// remove the worktree.
pub(crate) fn merged_tooltip(state: Option<&MergeState>) -> Option<String> {
    let summary = merged_summary(state)?;
    Some(if is_certainly_merged(state) {
        t!("merged-safe-to-remove", summary = summary)
    } else {
        summary
    })
}

/// What the removal dialog says of a merged branch, `None` for another.
pub(crate) fn removal_note(state: Option<&MergeState>, branch: &str) -> Option<String> {
    let Some(MergeState::Merged { evidence, into }) = state else {
        return None;
    };
    Some(match evidence {
        MergeEvidence::UpstreamGone => t!(
            "merged-removal-note-upstream-gone",
            branch = branch.to_owned()
        ),
        MergeEvidence::Ancestor
        | MergeEvidence::PatchEquivalent
        | MergeEvidence::PullRequest { .. } => t!(
            "merged-removal-note",
            branch = branch.to_owned(),
            into = into.clone()
        ),
    })
}

#[cfg(test)]
mod tests {
    use multishell_core::model::project::ProjectId;
    use std::path::Path;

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

    #[test]
    fn a_merged_glyph_says_where_it_landed_and_only_proof_says_it_is_safe_to_remove() {
        let merged = |evidence| MergeState::Merged {
            evidence,
            into: "origin/main".to_owned(),
        };
        assert_eq!(
            merged_tooltip(Some(&merged(MergeEvidence::Ancestor))).as_deref(),
            Some("Merged into origin/main · safe to remove")
        );
        assert_eq!(
            merged_tooltip(Some(&merged(MergeEvidence::UpstreamGone))).as_deref(),
            Some("Its upstream branch is gone from the remote")
        );
        let by_pull_request = merged(MergeEvidence::PullRequest { number: 12345 });
        assert_eq!(
            merged_tooltip(Some(&by_pull_request)).as_deref(),
            Some("Merged into origin/main by pull request #12345 · safe to remove")
        );
        assert_eq!(merged_tooltip(Some(&MergeState::Unmerged)), None);
    }

    #[test]
    fn a_merged_branch_loses_its_badge_to_work_not_pushed_but_not_for_never_being_pushed() {
        let merged = MergeState::Merged {
            evidence: MergeEvidence::PatchEquivalent,
            into: "origin/main".to_owned(),
        };
        let never_pushed = status(0, 0, 0, 2);
        let past_its_upstream = WorktreeStatus {
            upstream: Some("origin/feat".to_owned()),
            ..never_pushed.clone()
        };

        assert!(shows_merged_badge(Some(&merged), Some(&never_pushed)));
        assert!(!shows_merged_badge(Some(&merged), Some(&past_its_upstream)));
    }

    #[test]
    fn counts_are_grouped_from_five_digits() {
        assert_eq!(line_count_text(9_999, ","), "9999");
        assert_eq!(line_count_text(16_621, ","), "16,621");
        assert_eq!(line_count_text(1_234_567, ","), "1,234,567");
    }

    #[test]
    fn counts_are_grouped_with_the_locales_separator() {
        assert_eq!(line_count_text(16_621, "."), "16.621");
        assert_eq!(
            line_count_text(1_234_567, "\u{202F}"),
            "1\u{202F}234\u{202F}567"
        );
    }

    #[test]
    fn a_crowded_row_drops_its_count_then_its_services_then_narrows_and_drops_its_counts() {
        let width = |fit: RowBadgeFit| {
            let git = match fit.git {
                Some(GitBadgeForm::Full) => 60.0,
                Some(GitBadgeForm::WithoutFiles) => 40.0,
                Some(GitBadgeForm::Essentials) => 30.0,
                None => 0.0,
            };
            let services = if fit.shows_services { 25.0 } else { 0.0 };
            git + services + if fit.shows_count { 20.0 } else { 0.0 }
        };
        let fit = |room| row_badge_fit(room, width).0;
        assert_eq!(row_badge_fit(105.0, width), (ROW_BADGE_FITS[0], 105.0));
        assert_eq!(row_badge_fit(10.0, width), (ROW_BADGE_FITS[5], 0.0));
        assert_eq!(fit(104.0), ROW_BADGE_FITS[1]);
        assert!(fit(85.0).shows_services && !fit(85.0).shows_count);
        assert_eq!(fit(84.0), ROW_BADGE_FITS[2]);
        assert_eq!(fit(60.0).git, Some(GitBadgeForm::Full));
        assert_eq!(fit(45.0).git, Some(GitBadgeForm::WithoutFiles));
        assert_eq!(fit(30.0).git, Some(GitBadgeForm::Essentials));
        assert!(!fit(45.0).shows_services);
        assert_eq!(fit(10.0), ROW_BADGE_FITS[5]);
    }

    #[test]
    fn the_merged_glyph_applies_only_to_a_linked_worktree_on_a_branch_off_the_trunk() {
        let mut worktree = Worktree::new(
            Path::new("/w/feat"),
            ProjectId::new("/w/main"),
            "a".to_owned(),
        );
        assert!(!merge_badge_applies(&worktree, Some("main")));
        worktree.branch = Some("feat".to_owned());
        assert!(merge_badge_applies(&worktree, Some("main")));
        assert!(!merge_badge_applies(&worktree, Some("feat")));
        worktree.is_primary = true;
        assert!(!merge_badge_applies(&worktree, Some("main")));
    }

    #[test]
    fn work_the_worktree_alone_holds_hides_the_merged_glyph() {
        let merged = MergeState::Merged {
            evidence: MergeEvidence::PullRequest { number: 9 },
            into: "main".to_owned(),
        };
        let pushed_ahead = WorktreeStatus {
            upstream: Some("origin/feat".to_owned()),
            ahead: 1,
            ..WorktreeStatus::default()
        };
        assert!(shows_merged_badge(Some(&merged), None));
        assert!(shows_merged_badge(
            Some(&merged),
            Some(&WorktreeStatus::default())
        ));
        assert!(!shows_merged_badge(
            Some(&merged),
            Some(&status(1, 0, 0, 0))
        ));
        assert!(!shows_merged_badge(Some(&merged), Some(&pushed_ahead)));
        assert!(!shows_merged_badge(Some(&MergeState::Unmerged), None));
    }

    #[test]
    fn only_proof_of_a_merge_is_certain_and_each_kind_has_its_removal_note() {
        let squashed = MergeState::Merged {
            evidence: MergeEvidence::UpstreamGone,
            into: "origin/main".to_owned(),
        };
        let rebased = MergeState::Merged {
            evidence: MergeEvidence::PatchEquivalent,
            into: "origin/main".to_owned(),
        };
        assert!(is_certainly_merged(Some(&rebased)));
        assert!(!is_certainly_merged(Some(&squashed)));
        assert_eq!(
            removal_note(Some(&rebased), "feat").as_deref(),
            Some("feat is merged into origin/main.")
        );
        assert!(
            removal_note(Some(&squashed), "feat")
                .unwrap()
                .starts_with("feat tracked a remote branch")
        );
        assert_eq!(removal_note(Some(&MergeState::Unmerged), "feat"), None);
    }
}
