//! A project's list that failed to read, and how long a refusal of its remotes stands.

use std::time::{Duration, SystemTime};

use super::has_passed::has_passed;
use super::readings::ServiceReadFailure;

/// How long a refusal stands with the remotes unchanged: an Enterprise host is
/// not ours until `gh auth login` names it, and a GitLab mirror never resolves.
const REFUSAL_RECHECK: Duration = Duration::from_secs(600);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FailedRead {
    pub(super) failure: ServiceReadFailure,
    at: SystemTime,
}

impl FailedRead {
    pub(super) fn now(failure: ServiceReadFailure) -> FailedRead {
        FailedRead {
            failure,
            at: SystemTime::now(),
        }
    }

    /// A tool decides "not ours" from the remotes and its logins, so the same
    /// remotes get the same answer until a login may have changed it.
    pub(super) fn is_standing_refusal(&self) -> bool {
        self.failure == ServiceReadFailure::NotHosted
            && refusal_stands(Some(self.at), SystemTime::now())
    }
}

pub(super) fn refusal_stands(since: Option<SystemTime>, now: SystemTime) -> bool {
    since.is_some_and(|since| !has_passed(REFUSAL_RECHECK, since, now))
}
