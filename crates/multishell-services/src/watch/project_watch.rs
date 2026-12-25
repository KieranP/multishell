//! What the watch holds of one project between its reads.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use multishell_git::BranchUpstream;
use tokio::time::Instant;

use crate::branch_matching::ServiceAnswers;
use crate::ci_run::CiRun;
use crate::has_not_passed;
use crate::merged_heads::MergedHeads;
use crate::pull_request_merge::WriteNumber;
use crate::readings::ProjectServices;
use crate::service_order::ServiceProject;

#[derive(Default)]
pub(super) struct ProjectWatch {
    pub(super) order: ServiceProject,
    pub(super) trunk: String,
    /// Nothing is read before it, as what was pushed is not known.
    pub(super) has_scanned: bool,
    /// Each by the local branch a worktree has out.
    pub(super) upstreams: HashMap<String, BranchUpstream>,
    pub(super) tips: HashMap<String, String>,
    pub(super) answers: Arc<ServiceAnswers>,
    pub(super) merged_heads: MergedHeads,
    /// Moves as its tools or integrations do, which what was asked before predates. Never one
    /// another watch had, as a project may be taken away and added again during a read.
    pub(super) generation: u64,
    pub(super) first_generation: u64,
    /// That of the last read to end in the generation it began in, failed or not.
    pub(super) answered_generation: Option<u64>,
    /// `None` where it is due however recent the last read.
    pub(super) asked_at: Option<SystemTime>,
    pub(super) is_reading: bool,
    /// Asked for during a read; `true` where the pull requests are wanted too.
    pub(super) reads_again: Option<bool>,
    pub(super) settles_at: Option<Instant>,
    /// Read at the shorter pace of a return, once its next scan is in.
    pub(super) came_to_front: bool,
    /// Those a read under way is sure to show, `None` where it may miss one.
    pub(super) reading_through: Option<WriteNumber>,
    pub(super) writes_read_through: WriteNumber,
    pub(super) last_write_read_after: Option<WriteNumber>,
    pub(super) reported: Option<ProjectServices>,
}

impl ProjectWatch {
    pub(super) fn starting_at(generation: u64) -> ProjectWatch {
        ProjectWatch {
            generation,
            first_generation: generation,
            ..ProjectWatch::default()
        }
    }

    pub(super) fn worktree_folders(&self) -> Vec<PathBuf> {
        let worktrees = self.order.worktrees.iter();
        worktrees.map(|it| it.folder.clone()).collect()
    }

    pub(super) fn is_in_view(&self) -> bool {
        self.order.worktrees.iter().any(|it| it.is_in_view)
    }

    pub(super) fn is_due(&self, pace: Duration) -> bool {
        !self.is_reading
            && self
                .asked_at
                .is_none_or(|asked| !has_not_passed(pace, asked, SystemTime::now()))
    }

    pub(super) fn has_shown_run_under_way(&self) -> bool {
        let shown_branches = self
            .order
            .worktrees
            .iter()
            .filter(|it| it.is_in_view)
            .filter_map(|it| it.branch.as_ref());
        let reported = self.reported.as_ref();
        shown_branches
            .filter_map(|branch| reported?.branches.get(branch)?.ci_run.as_ref())
            .any(CiRun::is_under_way)
    }

    pub(super) fn upstreams_where(&self, holds: impl Fn(&str) -> bool) -> Vec<BranchUpstream> {
        self.upstreams
            .iter()
            .filter(|(branch, _)| holds(branch))
            .map(|(_, upstream)| upstream.clone())
            .collect()
    }

    pub(super) fn shown_upstreams(&self) -> Vec<BranchUpstream> {
        self.upstreams_where(|branch| {
            self.order
                .worktrees
                .iter()
                .any(|it| it.is_in_view && it.branch.as_deref() == Some(branch))
        })
    }
}
