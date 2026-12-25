use std::sync::atomic::{AtomicBool, Ordering};

use multishell_daemon::{
    CircleCiSlugFailure, GitHubCandidate, GitHubRepository, LoginEnvironment, RemoteRepository,
    test_support,
};
use multishell_git::test_repository::{git_for_tests, git_in, repository};
use multishell_git::{GitRemote, has_changes_past_head};

use super::*;

/// Answers with this machine's git for any host, but while `is_away`.
pub(crate) struct GitHere {
    pub(crate) git: PathBuf,
    pub(crate) environment: Arc<LoginEnvironment>,
    pub(crate) is_away: AtomicBool,
}

impl GitHere {
    pub(crate) fn new(git: PathBuf, environment: Arc<LoginEnvironment>) -> GitHere {
        GitHere {
            git,
            environment,
            is_away: AtomicBool::new(false),
        }
    }
}

impl Checkouts for GitHere {
    fn is_away(&self, _host: Option<&str>) -> bool {
        self.is_away.load(Ordering::SeqCst)
    }

    fn repository(
        &self,
        host: Option<&str>,
        question: RepositoryQuestion,
    ) -> Answering<RepositoryAnswer> {
        if self.is_away(host) {
            return Box::pin(async { RepositoryAnswer::NoAnswer });
        }
        let (git, environment) = (self.git.clone(), self.environment.clone());
        Box::pin(async move {
            match test_support::repository_facts(&question, &git, environment).await {
                Some(facts) => RepositoryAnswer::Facts(Box::new(facts)),
                None => RepositoryAnswer::FolderMissing,
            }
        })
    }

    fn has_changes_past_head(
        &self,
        _host: Option<&str>,
        project: PathBuf,
        asked: ChangesPastHead,
    ) -> Answering<Option<bool>> {
        let git = self.git.clone();
        Box::pin(async move { has_changes_past_head(&git, &project, &asked).await })
    }
}

/// A project cloned from `octocat/app`, its answers remembered by `repositories`.
struct Asked {
    _scratch: tempfile::TempDir,
    project: MachineFolder,
    host: Arc<GitHere>,
    repositories: Repositories,
}

impl Asked {
    fn new() -> Asked {
        let (scratch, folder) = repository();
        let origin = "https://github.com/octocat/app.git";
        git_in(&folder, &["remote", "add", "origin", origin]);
        let environment = Arc::new(LoginEnvironment::finding_no_tool());
        let host = Arc::new(GitHere::new(git_for_tests(), environment));
        Asked {
            _scratch: scratch,
            project: MachineFolder {
                host: Some("build-box".to_owned()),
                folder,
            },
            repositories: Repositories::new(host.clone()),
            host,
        }
    }

    async fn of_project(&self) -> Option<RepositoryFacts> {
        let asking = self
            .repositories
            .of_project(&self.project, Vec::new(), WantsGitHub::Yes);
        asking.await
    }
}

#[tokio::test]
async fn what_a_host_said_of_a_project_stands_while_it_is_away() {
    let asked = Asked::new();
    let said = asked.of_project().await;
    asked.host.is_away.store(true, Ordering::SeqCst);

    let while_away = asked.of_project().await;
    let folder = &asked.project.folder;
    let of_worktree = asked
        .repositories
        .of_worktree(&asked.project, folder, WantsGitHub::Yes)
        .await;

    assert!(said.is_some());
    assert_eq!(while_away, said);
    assert_eq!(of_worktree.ok(), said);
    assert_eq!(
        asked.repositories.circleci_slug_of(folder).as_deref(),
        Ok("gh/octocat/app")
    );
}

#[tokio::test]
async fn a_folder_that_went_has_no_repository_whatever_it_was_before() {
    let asked = Asked::new();
    asked.of_project().await.unwrap();
    std::fs::remove_dir_all(&asked.project.folder).unwrap();

    assert_eq!(asked.of_project().await, None);
}

#[tokio::test]
async fn a_project_taken_off_the_sidebar_is_forgotten() {
    let asked = Asked::new();
    asked.of_project().await.unwrap();
    asked.host.is_away.store(true, Ordering::SeqCst);

    asked.repositories.forget_projects_but(&HashSet::new());

    assert_eq!(asked.of_project().await, None);
}

#[test]
fn a_read_that_learnt_less_keeps_what_the_one_before_it_knew_of_the_same_remotes() {
    let remote = |url: &str| GitRemote {
        name: "origin".to_owned(),
        url: url.to_owned(),
        push_url: None,
    };
    let candidate = GitHubCandidate {
        repository: GitHubRepository {
            host: "github.com".to_owned(),
            repository: RemoteRepository {
                owner: "me".to_owned(),
                name: "app".to_owned(),
            },
        },
        is_set_default: false,
    };
    let known = RepositoryFacts {
        remotes: Some(vec![remote("https://github.com/me/app.git")]),
        github: Some(vec![candidate]),
        circleci_slug: Ok("gh/me/app".to_owned()),
        has_circleci_configuration: false,
    };
    let without_candidates = RepositoryFacts {
        github: None,
        ..known.clone()
    };
    let unnamed = RepositoryFacts {
        remotes: None,
        github: None,
        circleci_slug: Err(CircleCiSlugFailure::NotRun),
        has_circleci_configuration: true,
    };
    let of_others = RepositoryFacts {
        remotes: Some(vec![remote("https://github.com/you/app.git")]),
        ..without_candidates.clone()
    };

    let after_known = |read: RepositoryFacts| known_after(read, Some(known.clone()));

    assert_eq!(after_known(unnamed), known);
    assert_eq!(after_known(without_candidates), known);
    assert_eq!(after_known(of_others).github, None);
}
