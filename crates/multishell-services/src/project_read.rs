//! One read of a project's services: its pull requests and runs side by side.

use std::path::PathBuf;
use std::sync::Arc;

use multishell_daemon::WantsGitHub;
use multishell_git::{BranchUpstream, GitRemote};

use super::branch_matching::ServiceAnswers;
use super::checkouts::{MachineFolder, Repositories};
use super::ci_run_reads::{FollowedBranches, read_ci_runs};
use super::installed_tools::ProjectTools;
use super::pull_request_reads::read_pull_requests;
use super::repository_address::{CircleCiAddress, GitHubAddress};
use super::tool_runner::InstalledTool;

/// What a read asks for, the narrower first: of two queued, the greater stands for both.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum ReadScope {
    CiRuns,
    PullRequestsAndCiRuns,
}

pub(super) struct ProjectRead {
    pub(super) repositories: Repositories,
    pub(super) project: MachineFolder,
    pub(super) worktrees: Vec<PathBuf>,
    pub(super) tools: ProjectTools,
    pub(super) upstreams: Vec<BranchUpstream>,
    pub(super) shown_upstreams: Vec<BranchUpstream>,
    pub(super) trunk: String,
    pub(super) scope: ReadScope,
    pub(super) previous: Arc<ServiceAnswers>,
}

impl ProjectRead {
    /// `None` where nothing was asked, as `Repositories::of_project` says.
    pub(super) async fn run(self) -> Option<ServiceAnswers> {
        let repositories = &self.repositories;
        let facts = repositories
            .of_project(&self.project, self.worktrees.clone(), self.wants_github())
            .await?;
        // A failed git read is not a repository without remotes.
        let asked_of_gh = facts.remotes.clone().and_then(|remotes| {
            let gh = self.gh_to_ask(&remotes)?;
            Some((gh, remotes))
        });
        let runs_in = self.project.runs_tools_in();
        let circleci = self.tools.circleci.as_ref();
        // A stand-in's runs are of every repository, a scratch one with no file too.
        let is_stood_in_for = circleci.is_some_and(|it| it.stand_in().is_some());
        let is_configured = facts.has_circleci_configuration || is_stood_in_for;
        let pull_requests = async {
            let previous = self.previous.pull_requests.clone();
            self.tools.gh.as_ref()?;
            let Some((gh, remotes)) = asked_of_gh else {
                return previous;
            };
            let address = GitHubAddress::of(&facts, runs_in, gh).await;
            let (upstreams, trunk) = (&self.upstreams, &self.trunk);
            Some(read_pull_requests(gh, &address, upstreams, trunk, remotes, previous).await)
        };
        let ci_runs = async {
            let branches = FollowedBranches {
                upstreams: &self.upstreams,
                shown: &self.shown_upstreams,
            };
            Some(
                read_ci_runs(
                    circleci?,
                    &CircleCiAddress::of(&facts, runs_in),
                    is_configured,
                    branches,
                    facts.remotes.clone(),
                    self.previous.ci_runs.clone(),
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

    fn reads_pull_requests(&self) -> bool {
        self.scope == ReadScope::PullRequestsAndCiRuns
    }

    fn wants_github(&self) -> WantsGitHub {
        let asks = |gh: &InstalledTool| self.reads_pull_requests() && gh.stand_in().is_none();
        if !self.tools.gh.as_ref().is_some_and(asks) {
            return WantsGitHub::No;
        }
        match self.refused_remotes() {
            Some(refused) => WantsGitHub::UnlessRemotesAre(refused.to_vec()),
            None => WantsGitHub::Yes,
        }
    }

    fn refused_remotes(&self) -> Option<&[GitRemote]> {
        self.previous
            .pull_requests
            .as_ref()?
            .remotes_still_refused()
    }

    /// `None` where this read is not to ask of pull requests.
    fn gh_to_ask(&self, remotes: &[GitRemote]) -> Option<&InstalledTool> {
        let is_refused = self.refused_remotes() == Some(remotes);
        let gh = self.tools.gh.as_ref();
        gh.filter(|_| self.reads_pull_requests() && !is_refused)
    }
}
