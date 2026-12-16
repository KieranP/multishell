//! A project's pull requests: one list, each remote's repository as it is
//! named today, and alone each pushed branch the list left out.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::SystemTime;

use super::github;
use super::pull_request::PullRequest;
use super::readings::ServiceReadFailure;
use super::remote_repository::{RemoteRepository, pushed_repositories};
use super::tool_runner::{InstalledTool, ask_each};
use super::{has_hosted_remote, refusal_stands};
use crate::git::{BranchUpstream, GitRemote};

const BRANCH_LOOKUP_WIDTH: usize = 4;
const REPOSITORY_ASK_WIDTH: usize = 4;

/// What the host last answered, each part kept through a failed read after it.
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
    project: &Path,
    upstreams: &[BranchUpstream],
    trunk: &str,
    remotes: Vec<GitRemote>,
    previous: Option<PullRequestReading>,
) -> PullRequestReading {
    let mut reading = previous.unwrap_or_default();
    // The host decides "not ours" from the remotes and its logins, so the
    // same remotes get the same answer until a login may have changed it.
    if reading.failure == Some(ServiceReadFailure::NotHosted)
        && reading.remotes == remotes
        && refusal_stands(reading.not_hosted_since, SystemTime::now())
    {
        return reading;
    }
    reading.remotes = remotes;
    match read_list_and_lookups(gh, project, upstreams, trunk, &mut reading).await {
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
    project: &Path,
    upstreams: &[BranchUpstream],
    trunk: &str,
    reading: &mut PullRequestReading,
) -> Result<(Vec<PullRequest>, HashMap<String, PullRequestLookup>), ServiceReadFailure> {
    if !has_hosted_remote(&reading.remotes) {
        return Err(ServiceReadFailure::NotHosted);
    }
    let listed = github::pull_requests(gh, project).await?;
    name_current_repositories(gh, project, reading).await;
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
        let (gh, project) = (gh.clone(), project.to_path_buf());
        async move {
            let answer = github::pull_requests_headed_by(&gh, &project, &branch).await;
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
    project: &Path,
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
        let (gh, project) = (gh.clone(), project.to_path_buf());
        async move {
            let answer = github::repository_named_by(&gh, &project, &url).await;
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
