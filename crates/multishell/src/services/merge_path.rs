//! Where a pull request's way to its merge ends, and what its page says there.
//! See Docs/design/services/merge-path.md.

use multishell_core::model::settings::ServiceIntegration;
use multishell_daemon::{PullRequest, PullRequestState};

use super::service_name;
use super::wording::state_text;
use crate::words::t;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MergePathEnd {
    Closed,
    Merged { is_outgrown: bool },
}

impl MergePathEnd {
    /// `None` while it can still merge.
    pub(crate) fn of(pull_request: &PullRequest, is_outgrown: bool) -> Option<MergePathEnd> {
        match pull_request.state {
            PullRequestState::Closed => Some(MergePathEnd::Closed),
            PullRequestState::Merged => Some(MergePathEnd::Merged { is_outgrown }),
            PullRequestState::Draft | PullRequestState::Open => None,
        }
    }

    pub(crate) fn title(self, pull_request: &PullRequest) -> String {
        state_text(pull_request)
    }

    pub(crate) fn hint(self) -> Option<String> {
        match self {
            MergePathEnd::Closed => Some(t!(
                "merge-path-closed-hint",
                service = service_name(ServiceIntegration::GitHub)
            )),
            MergePathEnd::Merged { is_outgrown: true } => Some(t!("merge-path-outgrown-hint")),
            MergePathEnd::Merged { is_outgrown: false } => None,
        }
    }
}
