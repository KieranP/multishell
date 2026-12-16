//! One CI run of a branch, as its service lists them.

use serde::{Deserialize, Serialize};

use super::remote_repository::RemoteRepository;

/// The fewest characters git takes as naming one commit.
const SHORTEST_COMMIT_PREFIX: usize = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CiRunStatus {
    Passed,
    Failed,
    Running,
    /// Waiting on a person's approval.
    OnHold,
    Cancelled,
    /// In words this build does not know.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CiRun {
    pub id: String,
    /// By its name on the remote.
    pub branch: String,
    /// Which the service may shorten, and the local branch may not have yet.
    pub commit: String,
    pub subject: Option<String>,
    pub status: CiRunStatus,
    /// A run can have failed, one job down, and still be running the rest.
    pub is_finished: bool,
    /// Seconds since the epoch.
    pub created_at: Option<u64>,
    pub repository: Option<RemoteRepository>,
}

impl CiRun {
    /// One on hold waits on a person, perhaps for days.
    pub fn is_under_way(&self) -> bool {
        !self.is_finished && self.status != CiRunStatus::OnHold
    }

    /// Whether it ran `commit`, either of the two perhaps shortened.
    pub fn ran(&self, commit: &str) -> bool {
        let (shorter, longer) = match commit.len() < self.commit.len() {
            true => (commit, self.commit.as_str()),
            false => (self.commit.as_str(), commit),
        };
        shorter.len() >= SHORTEST_COMMIT_PREFIX && longer.starts_with(shorter)
    }
}
