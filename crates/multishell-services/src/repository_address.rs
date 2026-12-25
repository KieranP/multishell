//! What `gh` and `circleci` are told of the repository they are asked about, so
//! neither looks for it in the folder it runs in. See docs/develop/services.md.

use std::path::{Path, PathBuf};

use multishell_daemon::{GitHubRepository, RepositoryFacts};

use super::github::repository_choice::chosen_repository;
use super::readings::ServiceReadFailure;
use super::tool_runner::InstalledTool;

/// Where a tool given all it needs runs; every host has it.
pub(super) const NEUTRAL_FOLDER: &str = "/";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct GitHubAddress {
    /// Or why `gh` has no name for it.
    pub(super) repository: Result<GitHubRepository, ServiceReadFailure>,
    /// As `MachineFolder::runs_tools_in` says.
    pub(super) runs_in: PathBuf,
}

impl GitHubAddress {
    pub(super) async fn of(
        facts: &RepositoryFacts,
        runs_in: &Path,
        gh: &InstalledTool,
    ) -> GitHubAddress {
        let candidates = facts.github.as_deref().unwrap_or_default();
        GitHubAddress {
            repository: chosen_repository(candidates, gh, runs_in).await,
            runs_in: runs_in.to_path_buf(),
        }
    }

    /// `asked` of `gh`, naming the repository.
    pub(super) fn gh_arguments(&self, asked: &[&str]) -> Result<Vec<String>, ServiceReadFailure> {
        let GitHubRepository { host, repository } =
            self.repository.as_ref().map_err(Clone::clone)?;
        let name = format!("{host}/{}/{}", repository.owner, repository.name);
        Ok(with_flag(asked, "--repo", name))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CircleCiAddress {
    /// `gh/owner/name`, or the `circleci/organization/project` that only a
    /// checkout's `.circleci/info.yml` says, or why there is neither.
    pub(super) slug: Result<String, ServiceReadFailure>,
    /// As `MachineFolder::runs_tools_in` says.
    pub(super) runs_in: PathBuf,
}

impl CircleCiAddress {
    pub(super) fn of(facts: &RepositoryFacts, runs_in: &Path) -> CircleCiAddress {
        CircleCiAddress {
            slug: facts.circleci_slug.clone().map_err(Into::into),
            runs_in: runs_in.to_path_buf(),
        }
    }

    /// `asked` of `circleci`, naming the project.
    pub(super) fn circleci_arguments(
        &self,
        asked: &[&str],
    ) -> Result<Vec<String>, ServiceReadFailure> {
        Ok(with_flag(asked, "--project", self.slug.clone()?))
    }
}

fn with_flag(asked: &[&str], flag: &str, value: String) -> Vec<String> {
    let asked = asked.iter().map(|it| (*it).to_owned());
    asked.chain([flag.to_owned(), value]).collect()
}

#[cfg(test)]
mod tests;
