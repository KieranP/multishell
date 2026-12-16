//! One read of a project's services: its pull requests and runs side by side.

use std::path::{Path, PathBuf};

use super::branch_matching::ServiceAnswers;
use super::ci_run_reads::{FollowedBranches, read_ci_runs};
use super::circleci::CONFIGURATION_FILE;
use super::installed_tools::ProjectTools;
use super::pull_request_reads::read_pull_requests;
use crate::git::{BranchUpstream, remotes};

pub(super) struct ProjectRead {
    pub(super) git: PathBuf,
    pub(super) project: PathBuf,
    /// Whose checkouts may hold the CI service's file, a bare repository
    /// having none of its own.
    pub(super) worktrees: Vec<PathBuf>,
    pub(super) tools: ProjectTools,
    pub(super) upstreams: Vec<BranchUpstream>,
    pub(super) shown_upstreams: Vec<BranchUpstream>,
    pub(super) trunk: String,
    pub(super) reads_pull_requests: bool,
    pub(super) previous: ServiceAnswers,
}

impl ProjectRead {
    /// `None` where the project's folder is not there.
    pub(super) async fn run(self) -> Option<ServiceAnswers> {
        let circleci = self.tools.circleci.as_ref();
        // A stand-in's runs are of every repository, a scratch one with no file too.
        let is_stood_in_for = circleci.is_some_and(|it| it.stand_in().is_some());
        let is_configured = self.find_configuration().await? || is_stood_in_for;
        let remotes = remotes(&self.git, &self.project).await;
        let ServiceAnswers {
            pull_requests: previous_pull_requests,
            ci_runs: previous_ci_runs,
        } = self.previous;
        let pull_requests = async {
            let gh = self.tools.gh.as_ref()?;
            // A failed git read is not a repository without remotes.
            match remotes.clone().filter(|_| self.reads_pull_requests) {
                None => previous_pull_requests,
                Some(remotes) => Some(
                    read_pull_requests(
                        gh,
                        &self.project,
                        &self.upstreams,
                        &self.trunk,
                        remotes,
                        previous_pull_requests,
                    )
                    .await,
                ),
            }
        };
        let ci_runs = async {
            let circleci = self.tools.circleci.as_ref()?;
            let branches = FollowedBranches {
                upstreams: &self.upstreams,
                shown: &self.shown_upstreams,
            };
            Some(
                read_ci_runs(
                    circleci,
                    &self.project,
                    is_configured,
                    branches,
                    remotes.clone(),
                    previous_ci_runs,
                )
                .await,
            )
        };
        let (pull_requests, ci_runs) = tokio::join!(pull_requests, ci_runs);
        Some(ServiceAnswers {
            pull_requests,
            ci_runs,
        })
    }

    /// Off the runtime, as a stalled mount would hold its thread.
    async fn find_configuration(&self) -> Option<bool> {
        let project = self.project.clone();
        let folders: Vec<PathBuf> = [&self.project]
            .into_iter()
            .chain(&self.worktrees)
            .cloned()
            .collect();
        tokio::task::spawn_blocking(move || {
            let holds_file = |folder: &Path| folder.join(CONFIGURATION_FILE).exists();
            project
                .is_dir()
                .then(|| folders.iter().any(|it| holds_file(it)))
        })
        .await
        .ok()
        .flatten()
    }
}
