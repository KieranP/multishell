//! What a worktree's pull request and CI run are drawn as: their colours and
//! the dot on the pull request's corner. See docs/design/services/marks-and-pages.md.

use multishell_services::{
    BranchServices, CiRunStatus, PullRequest, PullRequestBlocker, PullRequestReview,
    PullRequestState,
};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection};

use super::merge_path::{MergeAction, MergePathEnd};

type ThemeColor = (InterfaceColorKey, InterfaceSection);

/// The glyphs a row draws, the pull request's first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ServiceMarks {
    pub(crate) pull_request: Option<PullRequestMark>,
    pub(crate) ci_run: Option<CiRunStatus>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PullRequestMark {
    pub(crate) state: PullRequestState,
    pub(crate) color: ThemeColor,
    pub(crate) corner: Option<ThemeColor>,
}

impl ServiceMarks {
    pub(super) fn of(services: &BranchServices) -> ServiceMarks {
        ServiceMarks {
            pull_request: services
                .pull_request
                .as_ref()
                .map(|it| PullRequestMark::of(it, InterfaceSection::ProjectsPanel)),
            ci_run: services.ci_run.as_ref().map(|run| run.status),
        }
    }

    pub(crate) fn count(self) -> usize {
        usize::from(self.pull_request.is_some()) + usize::from(self.ci_run.is_some())
    }
}

impl PullRequestMark {
    /// `area` is where it is drawn, whose greys it takes.
    pub(crate) fn of(pull_request: &PullRequest, area: InterfaceSection) -> PullRequestMark {
        use InterfaceColorKey::{Conflicts, Merged, Queued, TextSecondary, TextTertiary};
        let corner = if pull_request.blocker == Some(PullRequestBlocker::Conflicts) {
            Some((Conflicts, InterfaceSection::PullRequests))
        } else if pull_request.auto_merges_when_ready {
            Some((Queued, InterfaceSection::PullRequests))
        } else {
            None
        };
        let (color, corner) = match pull_request.state {
            PullRequestState::Closed => ((TextSecondary, area), None),
            PullRequestState::Merged => ((Merged, InterfaceSection::Git), None),
            PullRequestState::Draft => ((TextTertiary, area), corner),
            PullRequestState::Open => (open_color(pull_request, area), corner),
        };
        PullRequestMark {
            state: pull_request.state,
            color,
            corner,
        }
    }

    /// Where the merge path ends: green only where it merges now, with no corner.
    pub(crate) fn at_end(end: MergePathEnd) -> PullRequestMark {
        use InterfaceColorKey::{Merged, ReadyToMerge, TextSecondary, TextTertiary};
        let area = InterfaceSection::FilesPanel;
        let (state, color) = match end {
            MergePathEnd::Closed => (PullRequestState::Closed, (TextSecondary, area)),
            MergePathEnd::Merged { .. } => {
                (PullRequestState::Merged, (Merged, InterfaceSection::Git))
            }
            MergePathEnd::Offers(MergeAction::Merge) => {
                let green = (ReadyToMerge, InterfaceSection::PullRequests);
                (PullRequestState::Open, green)
            }
            MergePathEnd::Sent(_)
            | MergePathEnd::Offers(MergeAction::CancelAutoMerge | MergeAction::MergeWhenReady) => {
                (PullRequestState::Open, (TextSecondary, area))
            }
            MergePathEnd::WaitsOnChecksRead | MergePathEnd::WaitsOnSteps(_) => {
                (PullRequestState::Open, (TextTertiary, area))
            }
        };
        PullRequestMark {
            state,
            color,
            corner: None,
        }
    }
}

/// Red for changes asked for whatever else holds, green only where it would merge now.
fn open_color(pull_request: &PullRequest, area: InterfaceSection) -> ThemeColor {
    use InterfaceColorKey::{ChangesRequested, ReadyToMerge, Text, TextSecondary};
    if pull_request.review == PullRequestReview::ChangesRequested {
        return (ChangesRequested, InterfaceSection::PullRequests);
    }
    if pull_request.is_ready_to_merge {
        return (ReadyToMerge, InterfaceSection::PullRequests);
    }
    let key = match pull_request.review {
        PullRequestReview::Required => TextSecondary,
        PullRequestReview::Approved
        | PullRequestReview::NotRequired
        | PullRequestReview::ChangesRequested => Text,
    };
    (key, area)
}

pub(crate) fn ci_run_color(status: CiRunStatus, area: InterfaceSection) -> ThemeColor {
    use InterfaceColorKey::{Failed, OnHold, Passed, Running, TextSecondary};
    let key = match status {
        CiRunStatus::Passed => Passed,
        CiRunStatus::Failed => Failed,
        CiRunStatus::Running => Running,
        CiRunStatus::OnHold => OnHold,
        CiRunStatus::Cancelled | CiRunStatus::Unknown => {
            return (TextSecondary, area);
        }
    };
    (key, InterfaceSection::CiRuns)
}

#[cfg(test)]
mod tests {
    use super::super::samples::pull_request;
    use super::*;

    fn color(pull_request: &PullRequest) -> InterfaceColorKey {
        PullRequestMark::of(pull_request, InterfaceSection::Header)
            .color
            .0
    }

    #[test]
    fn a_cancelled_runs_grey_is_that_of_the_area_it_is_drawn_in() {
        for area in [InterfaceSection::ProjectsPanel, InterfaceSection::Header] {
            let grey = (InterfaceColorKey::TextSecondary, area);
            assert_eq!(ci_run_color(CiRunStatus::Cancelled, area), grey);
            let passed = (InterfaceColorKey::Passed, InterfaceSection::CiRuns);
            assert_eq!(ci_run_color(CiRunStatus::Passed, area), passed);
        }
    }

    #[test]
    fn an_open_pull_requests_colour_is_red_for_changes_then_green_when_it_would_merge() {
        let reviewed = |review, is_ready_to_merge| {
            color(&PullRequest {
                review,
                is_ready_to_merge,
                ..pull_request(1, PullRequestState::Open)
            })
        };
        use InterfaceColorKey::{ReadyToMerge, Text, TextSecondary};
        use PullRequestReview::*;

        assert_eq!(
            reviewed(ChangesRequested, true),
            InterfaceColorKey::ChangesRequested
        );
        assert_eq!(reviewed(Approved, true), ReadyToMerge);
        assert_eq!(reviewed(Approved, false), Text);
        assert_eq!(reviewed(NotRequired, false), Text);
        assert_eq!(reviewed(Required, false), TextSecondary);
    }

    #[test]
    fn a_draft_is_faint_though_it_is_approved_and_would_merge() {
        let approved = PullRequest {
            review: PullRequestReview::Approved,
            is_ready_to_merge: true,
            ..pull_request(1, PullRequestState::Draft)
        };

        assert_eq!(color(&approved), InterfaceColorKey::TextTertiary);
    }

    #[test]
    fn the_paths_end_is_green_only_where_it_merges_now() {
        let color = |end| PullRequestMark::at_end(end).color.0;
        use InterfaceColorKey::{ReadyToMerge, TextSecondary, TextTertiary};

        assert_eq!(
            color(MergePathEnd::Offers(MergeAction::Merge)),
            ReadyToMerge
        );
        assert_eq!(
            color(MergePathEnd::Offers(MergeAction::MergeWhenReady)),
            TextSecondary
        );
        assert_eq!(color(MergePathEnd::WaitsOnSteps(1)), TextTertiary);
        assert_eq!(color(MergePathEnd::Closed), TextSecondary);
        assert_eq!(
            color(MergePathEnd::Merged { is_outgrown: false }),
            InterfaceColorKey::Merged
        );
    }

    #[test]
    fn a_settled_pull_request_has_no_corner_and_a_conflict_hides_a_queued_merge() {
        let cornered = |state, blocker| {
            let cornered = PullRequest {
                blocker,
                auto_merges_when_ready: true,
                ..pull_request(1, state)
            };
            let mark = PullRequestMark::of(&cornered, InterfaceSection::Header);
            mark.corner.map(|(key, _)| key)
        };
        let conflicts = Some(PullRequestBlocker::Conflicts);
        use InterfaceColorKey::{Conflicts, Queued};

        assert_eq!(cornered(PullRequestState::Open, conflicts), Some(Conflicts));
        assert_eq!(
            cornered(PullRequestState::Draft, Some(PullRequestBlocker::Blocked)),
            Some(Queued)
        );
        assert_eq!(cornered(PullRequestState::Closed, conflicts), None);
        assert_eq!(cornered(PullRequestState::Merged, conflicts), None);
    }
}
