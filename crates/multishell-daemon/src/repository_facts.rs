//! What only the machine holding a checkout can say of its repository, enough
//! for `gh` and `circleci` to be asked about it from elsewhere. Neither runs.

mod circleci_slug;
mod github_candidates;
mod question;
mod remote_repository;
mod remote_url;
mod ssh_aliases;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use multishell_core::shared::system_words::system_words;
use multishell_git::{GitRemote, remote_settings, remotes};
use serde::{Deserialize, Serialize};

pub use circleci_slug::CircleCiSlugFailure;
use circleci_slug::{LINK_FILE, project_slug};
use github_candidates::candidates_of;
pub use github_candidates::{GITHUB_HOST, GitHubCandidate, GitHubRepository};
pub use question::{RepositoryQuestion, WantsGitHub};
pub use remote_repository::RemoteRepository;
use remote_url::without_login;

use crate::blocking_work::on_blocking_thread;
use crate::login_environment::LoginEnvironment;

/// A repository without it runs nothing at CircleCI.
const CONFIGURATION_FILE: &str = ".circleci/config.yml";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepositoryFacts {
    /// Without a login in any URL. `None` where git could not say, which is not
    /// having none.
    pub remotes: Option<Vec<GitRemote>>,
    /// Those `gh` could mean, in the order it prefers them. `None` where they
    /// were not wanted.
    pub github: Option<Vec<GitHubCandidate>>,
    pub circleci_slug: Result<String, CircleCiSlugFailure>,
    /// In the project's checkout or any of its worktrees'.
    pub has_circleci_configuration: bool,
}

impl RepositoryFacts {
    /// `None` where the folder is not there. `ssh_environment` is what ssh runs
    /// with, asked only where GitHub's candidates are wanted.
    pub(crate) async fn answering(
        question: &RepositoryQuestion,
        git: &Path,
        ssh_environment: impl Future<Output = Arc<LoginEnvironment>>,
    ) -> Option<RepositoryFacts> {
        let RepositoryQuestion {
            folder,
            worktrees,
            github,
        } = question;
        let files = CircleCiFiles::read(folder, worktrees).await?;
        let remotes = remotes_without_logins(git, folder).await;
        let settings = remote_settings(git, folder).await;
        let wants_github = match github {
            WantsGitHub::No => false,
            WantsGitHub::Yes => true,
            WantsGitHub::UnlessRemotesAre(refused) => remotes.as_ref() != Some(refused),
        };
        let github = match (&remotes, &settings) {
            (Some(remotes), Some(settings)) if wants_github => {
                let environment = ssh_environment.await;
                Some(candidates_of(remotes, settings, &environment, folder).await)
            }
            _ => None,
        };
        // Without its set default the wrong repository could be taken for it.
        let remotes = remotes.filter(|_| settings.is_some());
        let circleci_slug = match (&files.link, &settings) {
            (Err(error), _) => Err(CircleCiSlugFailure::Said(format!(
                "reading {LINK_FILE}: {}",
                system_words(error)
            ))),
            (Ok(None), None) => Err(CircleCiSlugFailure::NotRun),
            (Ok(link), settings) => {
                let origin = settings.as_ref().and_then(|it| it.get("origin"));
                let origin_url = origin.and_then(|it| it.written_url.as_deref());
                project_slug(link.as_deref(), origin_url)
            }
        };
        Some(RepositoryFacts {
            remotes,
            github,
            circleci_slug,
            has_circleci_configuration: files.has_configuration,
        })
    }
}

/// `git remote` prints a login in a URL, which neither leaves this machine nor
/// goes on a tool's command line.
async fn remotes_without_logins(git: &Path, folder: &Path) -> Option<Vec<GitRemote>> {
    let mut remotes = remotes(git, folder).await?;
    for remote in &mut remotes {
        remote.url = without_login(&remote.url);
        remote.push_url = remote.push_url.as_deref().map(without_login);
    }
    Some(remotes)
}

struct CircleCiFiles {
    /// `None` where the checkout is not linked to a project.
    link: io::Result<Option<String>>,
    has_configuration: bool,
}

impl CircleCiFiles {
    /// Off the runtime, as a stalled mount would hold its thread.
    async fn read(folder: &Path, worktrees: &[PathBuf]) -> Option<CircleCiFiles> {
        let (folder, worktrees) = (folder.to_path_buf(), worktrees.to_vec());
        on_blocking_thread(move || {
            let holds_configuration = |it: &PathBuf| it.join(CONFIGURATION_FILE).exists();
            folder.is_dir().then(|| CircleCiFiles {
                link: link_in(&folder),
                has_configuration: holds_configuration(&folder)
                    || worktrees.iter().any(holds_configuration),
            })
        })
        .await
        .ok()
        .flatten()
    }
}

fn link_in(folder: &Path) -> io::Result<Option<String>> {
    match std::fs::read(folder.join(LINK_FILE)) {
        Ok(link) => Ok(Some(String::from_utf8_lossy(&link).into_owned())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests;
