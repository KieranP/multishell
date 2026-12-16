//! One CI run of a branch, as its service lists them, and what its jobs did.

use serde::{Deserialize, Serialize};

use super::ci_failure_report::CiFailureReport;
use super::readings::ServiceReadFailure;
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

impl CiRunStatus {
    pub(crate) const ALL: [CiRunStatus; 6] = [
        CiRunStatus::Passed,
        CiRunStatus::Failed,
        CiRunStatus::Running,
        CiRunStatus::OnHold,
        CiRunStatus::Cancelled,
        CiRunStatus::Unknown,
    ];

    /// As `worktrees show` prints it.
    pub fn word(self) -> &'static str {
        match self {
            CiRunStatus::Passed => "passed",
            CiRunStatus::Failed => "failed",
            CiRunStatus::Running => "running",
            CiRunStatus::OnHold => "on-hold",
            CiRunStatus::Cancelled => "cancelled",
            CiRunStatus::Unknown => "unknown",
        }
    }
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CiWorkflow {
    pub name: String,
    pub status: CiRunStatus,
    pub jobs: Vec<CiJob>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CiJob {
    /// What the service finds its page by, `None` where it gave none.
    pub id: Option<String>,
    pub name: String,
    pub status: CiRunStatus,
}

/// A run's workflows and what it reports as last read, each with why its own
/// last read failed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CiRunDetails {
    /// The run's id.
    pub run: String,
    pub workflows: Option<Vec<CiWorkflow>>,
    pub failure: Option<ServiceReadFailure>,
    /// `None` until the run ends failed, as its jobs have none before.
    pub report: Option<CiFailureReport>,
    pub report_failure: Option<ServiceReadFailure>,
}

impl CiRun {
    /// One on hold waits on a person, perhaps for days.
    pub fn is_under_way(&self) -> bool {
        !self.is_finished && self.status != CiRunStatus::OnHold
    }

    /// Its service has one only once every job has stopped.
    pub fn has_failure_report(&self) -> bool {
        self.is_finished && self.status == CiRunStatus::Failed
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
