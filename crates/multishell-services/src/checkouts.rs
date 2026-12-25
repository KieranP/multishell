//! What the services' reads need of the machine with a project's checkout, which
//! need not be this one. See docs/develop/services.md.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use multishell_core::model::project::HostName;
use multishell_daemon::{RepositoryFacts, RepositoryQuestion, WantsGitHub};
use multishell_git::ChangesPastHead;

use super::readings::ServiceReadFailure;
use super::repository_address::NEUTRAL_FOLDER;
use super::tool_runner::READ_TIMEOUT;

pub(crate) type Answering<Answer> = Pin<Box<dyn Future<Output = Answer> + Send>>;

/// Each `host` is `None` for this machine.
pub(crate) trait Checkouts: Send + Sync {
    /// Whether it cannot be asked now, so no scan of its is to be waited for.
    fn is_away(&self, host: Option<&str>) -> bool;

    fn repository(
        &self,
        host: Option<&str>,
        question: RepositoryQuestion,
    ) -> Answering<RepositoryAnswer>;

    /// `None` where git could not say or could not be asked.
    fn has_changes_past_head(
        &self,
        host: Option<&str>,
        project: PathBuf,
        asked: ChangesPastHead,
    ) -> Answering<Option<bool>>;
}

/// A project's or a worktree's folder, and the machine it is on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MachineFolder {
    /// `None` for this machine.
    pub host: Option<HostName>,
    pub folder: PathBuf,
}

impl MachineFolder {
    /// Where a tool of this machine runs for it, as asdf and mise pick a tool's
    /// version by the folder; one every machine has where it is on another.
    pub(super) fn runs_tools_in(&self) -> &Path {
        match self.host {
            None => &self.folder,
            Some(_) => Path::new(NEUTRAL_FOLDER),
        }
    }
}

pub(crate) enum RepositoryAnswer {
    Facts(Box<RepositoryFacts>),
    FolderMissing,
    /// Its machine is away or could not say.
    NoAnswer,
}

/// Each project's repository as its machine last said it, which stands while
/// that machine is away.
#[derive(Clone)]
pub(super) struct Repositories {
    pub(super) checkouts: Arc<dyn Checkouts>,
    /// By the project's folder.
    known: Arc<Mutex<HashMap<PathBuf, RepositoryFacts>>>,
}

impl Repositories {
    pub(super) fn new(checkouts: Arc<dyn Checkouts>) -> Repositories {
        Repositories {
            checkouts,
            known: Arc::default(),
        }
    }

    /// `None` where the folder is not there, or its machine is away and never
    /// said what repository it is.
    pub(super) async fn of_project(
        &self,
        project: &MachineFolder,
        worktrees: Vec<PathBuf>,
        github: WantsGitHub,
    ) -> Option<RepositoryFacts> {
        let question = RepositoryQuestion {
            folder: project.folder.clone(),
            worktrees,
            github,
        };
        let facts = self.ask(project, &project.folder, question).await?;
        let mut known = self.known();
        let before = known.remove(&project.folder);
        known.insert(project.folder.clone(), known_after(facts.clone(), before));
        Some(facts)
    }

    /// As its own checkout says, which may be linked to a CircleCI project of its own.
    pub(super) async fn of_worktree(
        &self,
        worktree: &MachineFolder,
        project: &Path,
        github: WantsGitHub,
    ) -> Result<RepositoryFacts, ServiceReadFailure> {
        let question = RepositoryQuestion {
            folder: worktree.folder.clone(),
            worktrees: Vec::new(),
            github,
        };
        let facts = self.ask(worktree, project, question).await;
        facts.ok_or(ServiceReadFailure::NotRun)
    }

    async fn ask(
        &self,
        asked: &MachineFolder,
        project: &Path,
        question: RepositoryQuestion,
    ) -> Option<RepositoryFacts> {
        let asking = self.checkouts.repository(asked.host.as_deref(), question);
        match tokio::time::timeout(READ_TIMEOUT, asking).await {
            Ok(RepositoryAnswer::Facts(facts)) => Some(*facts),
            Ok(RepositoryAnswer::FolderMissing) => None,
            Ok(RepositoryAnswer::NoAnswer) | Err(_) => self.known().get(project).cloned(),
        }
    }

    pub(super) fn circleci_slug_of(&self, project: &Path) -> Result<String, ServiceReadFailure> {
        match self.known().get(project) {
            Some(facts) => facts.circleci_slug.clone().map_err(Into::into),
            None => Err(ServiceReadFailure::NotRun),
        }
    }

    pub(super) fn forget_projects_but(&self, kept: &HashSet<&Path>) {
        self.known()
            .retain(|project, _| kept.contains(project.as_path()));
    }

    fn known(&self) -> MutexGuard<'_, HashMap<PathBuf, RepositoryFacts>> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What is known of a repository once it is read again. A read that could not name the
/// remotes, or did not want GitHub's candidates for the same ones, keeps those.
fn known_after(mut read: RepositoryFacts, before: Option<RepositoryFacts>) -> RepositoryFacts {
    let Some(before) = before else {
        return read;
    };
    if read.remotes.is_none() {
        return before;
    }
    if read.remotes == before.remotes {
        read.github = read.github.or(before.github);
    }
    read
}

#[cfg(test)]
pub(super) mod tests;
