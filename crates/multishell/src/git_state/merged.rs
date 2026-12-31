//! When a worktree's branch counts as merged, and the words for where it landed. See
//! docs/design/merged-branch.md.

use multishell_core::model::worktree::Worktree;
use multishell_git::{MergeEvidence, MergeState, WorktreeStatus};

use crate::words::t;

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
    use std::path::Path;

    use multishell_core::model::project::ProjectId;

    use super::*;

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
        let never_pushed = WorktreeStatus {
            ahead: 2,
            ..WorktreeStatus::default()
        };
        let past_its_upstream = WorktreeStatus {
            upstream: Some("origin/feat".to_owned()),
            ..never_pushed.clone()
        };

        assert!(shows_merged_badge(Some(&merged), Some(&never_pushed)));
        assert!(!shows_merged_badge(Some(&merged), Some(&past_its_upstream)));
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
        let edited = WorktreeStatus {
            changed_files: 1,
            insertions: 1,
            ..WorktreeStatus::default()
        };
        assert!(shows_merged_badge(Some(&merged), None));
        assert!(shows_merged_badge(
            Some(&merged),
            Some(&WorktreeStatus::default())
        ));
        assert!(!shows_merged_badge(Some(&merged), Some(&edited)));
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
