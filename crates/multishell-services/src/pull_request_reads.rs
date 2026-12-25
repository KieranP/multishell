//! A project's pull requests: one list, each remote's repository as it is
//! named today, and alone each pushed branch the list left out.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::SystemTime;

use multishell_daemon::RemoteRepository;
use multishell_git::{BranchUpstream, GitRemote};

use super::github;
use super::pull_request::PullRequest;
use super::pushed_repositories::pushed_repositories;
use super::readings::ServiceReadFailure;
use super::repository_address::GitHubAddress;
use super::tool_runner::{BRANCH_LOOKUP_WIDTH, InstalledTool, ask_each};
use super::{has_hosted_remote, refusal_stands};

const REPOSITORY_ASK_WIDTH: usize = 4;

/// What GitHub last answered, each part kept through a failed read after it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct PullRequestReading {
    /// The list, then what each branch asked alone heads.
    pub(super) pull_requests: Vec<PullRequest>,
    /// The branches the list left out, by their name on the remote.
    lookups: HashMap<String, PullRequestLookup>,
    pub(super) remotes: Vec<GitRemote>,
    /// What each push URL names today: a renamed repository's pull requests
    /// come under its new name.
    pub(super) current_repositories: HashMap<String, RemoteRepository>,
    remote_url_failures: HashMap<String, SystemTime>,
    pub(super) answered_at: Option<SystemTime>,
    pub(super) failure: Option<ServiceReadFailure>,
    not_hosted_since: Option<SystemTime>,
}

impl PullRequestReading {
    /// `gh` decides "not ours" from the remotes and its logins, so the
    /// same remotes get the same answer until a login may have changed it.
    pub(super) fn remotes_still_refused(&self) -> Option<&[GitRemote]> {
        let is_refused = self.failure == Some(ServiceReadFailure::NotHosted)
            && refusal_stands(self.not_hosted_since, SystemTime::now());
        is_refused.then_some(self.remotes.as_slice())
    }
}

#[cfg(test)]
impl PullRequestReading {
    pub(super) fn showing(
        pull_requests: Vec<PullRequest>,
        remotes: Vec<GitRemote>,
    ) -> PullRequestReading {
        PullRequestReading {
            pull_requests,
            remotes,
            ..PullRequestReading::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PullRequestLookup {
    upstream_tip: Option<String>,
    pull_requests: Vec<PullRequest>,
}

impl PullRequestLookup {
    /// Asked again once the branch is pushed to, or while one of its own is open:
    /// its review, checks and merge move with no push.
    fn still_answers(&self, tip: Option<&str>, repositories: &[RemoteRepository]) -> bool {
        tip == self.upstream_tip.as_deref()
            && !self
                .pull_requests
                .iter()
                .any(|it| !it.state.is_settled() && it.is_headed_where_known(repositories))
    }
}

/// `trunk` is not asked alone: forks open pull requests from theirs.
pub(super) async fn read_pull_requests(
    gh: &InstalledTool,
    repository: &GitHubAddress,
    upstreams: &[BranchUpstream],
    trunk: &str,
    remotes: Vec<GitRemote>,
    previous: Option<PullRequestReading>,
) -> PullRequestReading {
    let mut reading = previous.unwrap_or_default();
    reading.remotes = remotes;
    match read_list_and_lookups(gh, repository, upstreams, trunk, &mut reading).await {
        Ok((listed, lookups)) => {
            let mut looked_up: Vec<_> = lookups.iter().collect();
            looked_up.sort_by_key(|(branch, _)| *branch);
            reading.pull_requests = listed
                .into_iter()
                .chain(
                    looked_up
                        .into_iter()
                        .flat_map(|(_, lookup)| lookup.pull_requests.clone()),
                )
                .collect();
            reading.lookups = lookups;
            reading.answered_at = Some(SystemTime::now());
            reading.failure = None;
            reading.not_hosted_since = None;
        }
        Err(failure) => {
            if failure == ServiceReadFailure::NotHosted {
                reading.pull_requests = Vec::new();
                reading.lookups = HashMap::new();
                reading.not_hosted_since = Some(SystemTime::now());
            }
            reading.failure = Some(failure);
        }
    }
    reading
}

/// Any branch failing to answer fails the read, which keeps the lookups before it.
async fn read_list_and_lookups(
    gh: &InstalledTool,
    repository: &GitHubAddress,
    upstreams: &[BranchUpstream],
    trunk: &str,
    reading: &mut PullRequestReading,
) -> Result<(Vec<PullRequest>, HashMap<String, PullRequestLookup>), ServiceReadFailure> {
    if !has_hosted_remote(&reading.remotes) {
        return Err(ServiceReadFailure::NotHosted);
    }
    let listed = github::pull_requests(gh, repository).await?;
    name_current_repositories(gh, &repository.runs_in, reading).await;
    let mut lookups = HashMap::new();
    let mut asking: HashMap<String, Option<String>> = HashMap::new();
    for upstream in upstreams.iter().filter(|it| it.branch != trunk) {
        let repositories = pushed_repositories(
            &upstream.remote,
            &reading.remotes,
            &reading.current_repositories,
        );
        let is_listed = listed
            .iter()
            .any(|it| it.head_branch == upstream.branch && it.is_headed_where_known(&repositories));
        if is_listed {
            continue;
        }
        let tip = upstream.tip.as_deref();
        match reading.lookups.get(&upstream.branch) {
            Some(kept) if kept.still_answers(tip, &repositories) => {
                lookups.insert(upstream.branch.clone(), kept.clone());
            }
            _ => {
                asking.insert(upstream.branch.clone(), upstream.tip.clone());
            }
        }
    }
    let answers = ask_each(asking, BRANCH_LOOKUP_WIDTH, |(branch, upstream_tip)| {
        let (gh, repository) = (gh.clone(), repository.clone());
        async move {
            let answer = github::pull_requests_headed_by(&gh, &repository, &branch).await;
            (branch, upstream_tip, answer)
        }
    })
    .await;
    for (branch, upstream_tip, answer) in answers {
        let lookup = PullRequestLookup {
            upstream_tip,
            pull_requests: answer?,
        };
        lookups.insert(branch, lookup);
    }
    Ok((listed, lookups))
}

/// Each push URL asked once while its remote stays; one that failed waits.
async fn name_current_repositories(
    gh: &InstalledTool,
    runs_in: &Path,
    reading: &mut PullRequestReading,
) {
    let urls: HashSet<String> = reading
        .remotes
        .iter()
        .filter(|remote| RemoteRepository::pushed_by(remote).is_some())
        .map(|remote| remote.effective_push_url().to_owned())
        .collect();
    reading
        .current_repositories
        .retain(|url, _| urls.contains(url));
    reading
        .remote_url_failures
        .retain(|url, _| urls.contains(url));
    let now = SystemTime::now();
    let asking: Vec<String> = urls
        .into_iter()
        .filter(|url| !reading.current_repositories.contains_key(url))
        .filter(|url| !refusal_stands(reading.remote_url_failures.get(url).copied(), now))
        .collect();
    let answers = ask_each(asking, REPOSITORY_ASK_WIDTH, |url| {
        let (gh, runs_in) = (gh.clone(), runs_in.to_path_buf());
        async move {
            let answer = github::repository_named_by(&gh, &runs_in, &url).await;
            (url, answer)
        }
    })
    .await;
    for (url, answer) in answers {
        match answer {
            Ok(repository) => {
                reading.remote_url_failures.remove(&url);
                reading.current_repositories.insert(url, repository);
            }
            Err(_) => {
                reading.remote_url_failures.insert(url, SystemTime::now());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::branch_matching::tests::pull_request;
    use crate::pull_request::PullRequestState::{self, Closed, Draft, Merged, Open};

    fn still_answers(asked: &[(PullRequestState, &str)], tip: Option<&str>) -> bool {
        let lookup = PullRequestLookup {
            upstream_tip: Some("a".to_owned()),
            pull_requests: asked
                .iter()
                .map(|(state, owner)| pull_request(1, owner, *state))
                .collect(),
        };
        let mine = pull_request(1, "me", Open).head_repository;
        lookup.still_answers(tip, &[mine])
    }

    #[test]
    fn a_settled_answer_or_none_stands_until_the_branch_is_pushed_to_or_deleted() {
        let settled: &[_] = &[(Merged, "me"), (Closed, "me")];
        for asked in [settled, &[]] {
            assert!(still_answers(asked, Some("a")));
            assert!(!still_answers(asked, Some("b")));
            assert!(!still_answers(asked, None));
        }
    }

    #[test]
    fn one_of_its_own_still_open_is_asked_again_every_read_and_a_forks_is_not() {
        for state in [Open, Draft] {
            assert!(!still_answers(&[(Merged, "me"), (state, "me")], Some("a")));
            assert!(still_answers(&[(state, "someone-else")], Some("a")));
        }
    }

    #[test]
    fn any_still_open_is_asked_again_where_the_remote_names_no_repository() {
        let lookup = PullRequestLookup {
            upstream_tip: None,
            pull_requests: vec![pull_request(1, "someone-else", Open)],
        };

        assert!(!lookup.still_answers(None, &[]));
    }
}
