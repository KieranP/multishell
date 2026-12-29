//! One CI run of a branch, as its service lists them, and what its jobs did.

use multishell_core::model::worktree::are_one_commit;
use multishell_core::shared::command_word::CommandWord;
use multishell_daemon::RemoteRepository;
use strum::VariantArray;

use super::ci_failure_report::CiFailureReport;
use super::readings::LastRead;

#[derive(Clone, Copy, Debug, PartialEq, Eq, VariantArray)]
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

impl CommandWord for CiRunStatus {
    /// As `worktrees show` prints it.
    fn word(self) -> &'static str {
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

impl CiRunStatus {
    /// `Unknown` is, or a word this build lacks would be asked every minute.
    pub(crate) fn is_settled(self) -> bool {
        !matches!(self, CiRunStatus::Running | CiRunStatus::OnHold)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CiWorkflow {
    pub name: String,
    pub status: CiRunStatus,
    pub jobs: Vec<CiJob>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CiJob {
    /// What the service finds its page by, `None` where it gave none.
    pub id: Option<String>,
    pub name: String,
    pub status: CiRunStatus,
}

/// A run's workflows and what it reports, each read apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CiRunDetails {
    /// The run's id.
    pub run: String,
    pub workflows: LastRead<Vec<CiWorkflow>>,
    /// Not read until the run ends failed, as its jobs have none before.
    pub report: LastRead<CiFailureReport>,
}

impl CiRun {
    /// One on hold waits on a person, perhaps for days.
    pub(crate) fn is_under_way(&self) -> bool {
        !self.is_finished && self.status != CiRunStatus::OnHold
    }

    /// Its service has one only once every job has stopped.
    pub fn has_failure_report(&self) -> bool {
        self.is_finished && self.status == CiRunStatus::Failed
    }

    /// Whether it ran `commit`, either of the two perhaps shortened.
    pub fn ran(&self, commit: &str) -> bool {
        are_one_commit(&self.commit, commit)
    }
}
