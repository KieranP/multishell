//! Each branch a worktree has out, matched to its pull request and run by the
//! name it is published under. See docs/design/services/branch-matching.md.

use std::collections::{HashMap, HashSet};
use std::time::SystemTime;

use multishell_git::{BranchUpstream, ChangesPastHead, GitRemote};

use super::ci_run::CiRun;
use super::ci_run_reads::CiRunReading;
use super::merged_heads::MergedHeads;
use super::pull_request::{PullRequest, PullRequestState};
use super::pull_request_reads::PullRequestReading;
use super::pushed_repositories::pushed_repositories;
use super::readings::{
    BranchServices, ProjectServices, ServiceReadFailure, ServiceReadProblem, ServiceReadSource,
    ServiceStanding, ServiceState,
};

/// What the services last said of one project.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ServiceAnswers {
    pub(super) pull_requests: Option<PullRequestReading>,
    pub(super) ci_runs: Option<CiRunReading>,
}

/// `tips` holds each branch a worktree has out; one nobody pushed has no
/// upstream, and so nothing to find.
pub(super) fn match_branches(
    answers: &ServiceAnswers,
    upstreams: &HashMap<String, BranchUpstream>,
    tips: &HashMap<String, String>,
    merged_heads: &MergedHeads,
) -> ProjectServices {
    let branches = tips
        .iter()
        .map(|(branch, tip)| {
            let upstream = upstreams.get(branch);
            let pull_request = upstream.and_then(|it| pull_request_of(it, answers));
            let past_head = changes_past_head(branch, tip, upstream, pull_request);
            let ci_run_problem = ci_run_problem(answers, upstream);
            let services = BranchServices {
                upstream: upstream.cloned(),
                local_tip: Some(tip.clone()),
                pull_request: pull_request.cloned(),
                is_pull_request_outgrown: past_head.is_some_and(|it| merged_heads.is_outgrown(&it)),
                ci_run: upstream.and_then(|it| run_of(it, answers)).cloned(),
                read_problem: pull_request_problem(answers).or_else(|| ci_run_problem.clone()),
                ci_run_problem,
            };
            (branch.clone(), services)
        })
        .collect();
    ProjectServices {
        pull_request_host: answers.pull_requests.as_ref().map(|it| ServiceState {
            has_answered: it.answered_at.is_some(),
            standing: standing(true, it.failure.as_ref()),
        }),
        ci_service: answers.ci_runs.as_ref().map(|it| ServiceState {
            has_answered: it.answered_at.is_some(),
            standing: standing(it.is_configured, it.failure.as_ref()),
        }),
        pushed_owners: answers
            .pull_requests
            .as_ref()
            .map(pushed_owners)
            .unwrap_or_default(),
        branches,
        ..ProjectServices::default()
    }
}

/// What git is to be asked of the shown merged pull requests.
pub(super) fn merged_head_questions(
    answers: &ServiceAnswers,
    upstreams: &HashMap<String, BranchUpstream>,
    tips: &HashMap<String, String>,
) -> HashSet<ChangesPastHead> {
    tips.iter()
        .filter_map(|(branch, tip)| {
            let upstream = upstreams.get(branch)?;
            let pull_request = pull_request_of(upstream, answers);
            changes_past_head(branch, tip, Some(upstream), pull_request)
        })
        .collect()
}

/// `None` where the branch is still at its merged head, or was not merged.
fn changes_past_head(
    branch: &str,
    tip: &str,
    upstream: Option<&BranchUpstream>,
    pull_request: Option<&PullRequest>,
) -> Option<ChangesPastHead> {
    let (upstream, pull_request) = (upstream?, pull_request?);
    (pull_request.state == PullRequestState::Merged && pull_request.head_commit != tip).then(|| {
        ChangesPastHead {
            head: pull_request.head_commit.clone(),
            tip: tip.to_owned(),
            own_remote_branch: format!("{}/{}", upstream.remote, upstream.branch),
            own_branch: branch.to_owned(),
        }
    })
}

fn pushed_owners(reading: &PullRequestReading) -> HashMap<String, String> {
    let owner = |remote: &GitRemote| {
        pushed_repositories(
            &remote.name,
            &reading.remotes,
            &reading.current_repositories,
        )
        .pop()
        .map(|it| (remote.name.clone(), it.owner))
    };
    reading.remotes.iter().filter_map(owner).collect()
}

fn standing(is_configured: bool, failure: Option<&ServiceReadFailure>) -> ServiceStanding {
    if !is_configured {
        ServiceStanding::NotConfigured
    } else if failure == Some(&ServiceReadFailure::NotHosted) {
        ServiceStanding::NotHosted
    } else {
        ServiceStanding::Read
    }
}

/// Headed by the upstream branch in the repository its remote's URL names. One
/// still open wins over a newer settled one.
fn pull_request_of<'a>(
    upstream: &BranchUpstream,
    answers: &'a ServiceAnswers,
) -> Option<&'a PullRequest> {
    let reading = answers.pull_requests.as_ref()?;
    let repositories = pushed_repositories(
        &upstream.remote,
        &reading.remotes,
        &reading.current_repositories,
    );
    reading
        .pull_requests
        .iter()
        .filter(|it| it.head_branch == upstream.branch && it.is_headed_in(&repositories))
        .max_by_key(|it| (!it.state.is_settled(), it.updated_at, it.number))
}

fn run_of<'a>(upstream: &BranchUpstream, answers: &'a ServiceAnswers) -> Option<&'a CiRun> {
    let runs = &answers.ci_runs.as_ref()?.runs_by_branch;
    runs.get(&upstream.branch)
        .filter(|run| ran_where_pushed(run, upstream, answers))
}

/// A fork's branch of the same name ran somewhere else. Where either side is
/// unsaid, the name alone decides.
pub(super) fn ran_where_pushed(
    run: &CiRun,
    upstream: &BranchUpstream,
    answers: &ServiceAnswers,
) -> bool {
    let (unlisted, unnamed) = (Vec::new(), HashMap::new());
    let remotes = answers.ci_runs.as_ref().map_or(&unlisted, |it| &it.remotes);
    let current_repositories = answers
        .pull_requests
        .as_ref()
        .map_or(&unnamed, |it| &it.current_repositories);
    let pushed_to = pushed_repositories(&upstream.remote, remotes, current_repositories);
    match &run.repository {
        Some(ran_in) if !pushed_to.is_empty() => ran_in.is_among(&pushed_to),
        _ => true,
    }
}

fn pull_request_problem(answers: &ServiceAnswers) -> Option<ServiceReadProblem> {
    let reading = answers.pull_requests.as_ref()?;
    let failure = reading.failure.as_ref()?;
    read_problem(
        ServiceReadSource::PullRequests,
        failure,
        reading.answered_at,
    )
}

fn ci_run_problem(
    answers: &ServiceAnswers,
    upstream: Option<&BranchUpstream>,
) -> Option<ServiceReadProblem> {
    let reading = answers.ci_runs.as_ref()?;
    let branch = upstream.map(|it| &it.branch);
    // A branch asked alone answers when it last did, not when the project did.
    let own_failure = branch.and_then(|it| reading.branch_failures.get(it));
    let answered_at = match own_failure {
        Some(_) => branch.and_then(|it| reading.branches_answered_at.get(it).copied()),
        None => reading.answered_at,
    };
    let failure = reading.failure.as_ref().or(own_failure)?;
    read_problem(ServiceReadSource::CiRuns, failure, answered_at)
}

/// A repository not on the service is no problem.
fn read_problem(
    source: ServiceReadSource,
    failure: &ServiceReadFailure,
    answered_at: Option<SystemTime>,
) -> Option<ServiceReadProblem> {
    (*failure != ServiceReadFailure::NotHosted).then(|| ServiceReadProblem {
        source,
        failure: failure.clone(),
        answered_at,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{CiRunStatus, PullRequestReview, RemoteRepository};

    fn repository(owner: &str) -> RemoteRepository {
        RemoteRepository {
            owner: owner.to_owned(),
            name: "app".to_owned(),
        }
    }

    pub(crate) fn pull_request(number: u64, owner: &str, state: PullRequestState) -> PullRequest {
        PullRequest {
            number,
            title: String::new(),
            url: String::new(),
            state,
            review: PullRequestReview::NotRequired,
            blocker: None,
            has_conflict_answer: true,
            auto_merges_when_ready: false,
            is_ready_to_merge: false,
            head_branch: "feat".to_owned(),
            head_commit: "abc".to_owned(),
            head_repository: repository(owner),
            base_branch: "main".to_owned(),
            updated_at: number,
        }
    }

    fn matched(answers: &ServiceAnswers, remote: &str) -> BranchServices {
        let upstream = BranchUpstream {
            remote: remote.to_owned(),
            branch: "feat".to_owned(),
            tip: None,
        };
        match_branches(
            answers,
            &HashMap::from([("mine".to_owned(), upstream)]),
            &HashMap::from([("mine".to_owned(), "abc".to_owned())]),
            &MergedHeads::default(),
        )
        .branches
        .remove("mine")
        .unwrap()
    }

    fn remotes() -> Vec<GitRemote> {
        ["octocat", "fork"]
            .map(|owner| GitRemote {
                name: owner.to_owned(),
                url: format!("git@github.com:{owner}/app.git"),
                push_url: None,
            })
            .to_vec()
    }

    #[test]
    fn the_newer_of_two_pull_requests_updated_in_one_second_wins_in_either_order() {
        let settled = |number| PullRequest {
            updated_at: 7,
            ..pull_request(number, "octocat", PullRequestState::Closed)
        };
        for listed in [[12, 11], [11, 12]] {
            let answers = ServiceAnswers {
                pull_requests: Some(PullRequestReading::showing(
                    listed.map(settled).to_vec(),
                    remotes(),
                )),
                ci_runs: None,
            };
            let shown = matched(&answers, "octocat");
            assert_eq!(shown.pull_request.map(|it| it.number), Some(12));
        }
    }

    #[test]
    fn an_open_pull_request_headed_in_the_remotes_own_repository_wins() {
        use PullRequestState::{Closed, Draft, Merged, Open};
        let answers = ServiceAnswers {
            pull_requests: Some(PullRequestReading::showing(
                vec![
                    pull_request(1, "OctoCat", Open),
                    pull_request(2, "octocat", Draft),
                    pull_request(3, "octocat", Closed),
                    pull_request(4, "stranger", Open),
                    pull_request(5, "fork", Merged),
                ],
                remotes(),
            )),
            ci_runs: None,
        };
        let number = |remote| matched(&answers, remote).pull_request.map(|it| it.number);

        assert_eq!(number("octocat"), Some(2));
        assert_eq!(number("fork"), Some(5));
        assert_eq!(number("unlisted"), None);
    }

    #[test]
    fn a_pull_request_merged_in_another_repository_from_the_same_commit_is_not_the_branchs() {
        let merged_by = |owner| ServiceAnswers {
            pull_requests: Some(PullRequestReading::showing(
                vec![pull_request(1, owner, PullRequestState::Merged)],
                remotes(),
            )),
            ci_runs: None,
        };

        assert_eq!(matched(&merged_by("fork"), "octocat").pull_request, None);
        let own = matched(&merged_by("octocat"), "octocat");
        assert_eq!(
            own.pull_request.unwrap().head_commit,
            own.local_tip.unwrap()
        );
    }

    fn run_in(repository: Option<RemoteRepository>) -> CiRun {
        CiRun {
            id: "r".to_owned(),
            branch: "feat".to_owned(),
            commit: "abc1234".to_owned(),
            subject: None,
            status: CiRunStatus::Passed,
            is_finished: true,
            created_at: None,
            repository,
        }
    }

    #[test]
    fn the_runs_own_problem_is_told_beside_the_pull_requests_where_both_failed() {
        let mut pull_requests = PullRequestReading::showing(Vec::new(), remotes());
        pull_requests.failure = Some(ServiceReadFailure::TimedOut);
        let mut ci_runs = CiRunReading::showing(run_in(None), remotes());
        ci_runs.failure = Some(ServiceReadFailure::LoggedOut);
        let mut answers = ServiceAnswers {
            pull_requests: Some(pull_requests),
            ci_runs: Some(ci_runs),
        };
        let failures = |answers: &ServiceAnswers| {
            let services = matched(answers, "octocat");
            [services.read_problem, services.ci_run_problem].map(|it| it.map(|it| it.failure))
        };

        let (timed_out, logged_out) = (ServiceReadFailure::TimedOut, ServiceReadFailure::LoggedOut);
        assert_eq!(
            failures(&answers),
            [Some(timed_out.clone()), Some(logged_out.clone())]
        );
        answers.pull_requests = None;
        assert_eq!(
            failures(&answers),
            [Some(logged_out.clone()), Some(logged_out)]
        );
        answers.ci_runs = None;
        let mut pull_requests = PullRequestReading::showing(Vec::new(), remotes());
        pull_requests.failure = Some(timed_out.clone());
        answers.pull_requests = Some(pull_requests);
        assert_eq!(failures(&answers), [Some(timed_out), None]);
    }

    #[test]
    fn a_run_in_another_repository_is_not_this_branchs_and_one_of_no_repository_is() {
        let shown = |ran_in: Option<RemoteRepository>| {
            let reading = CiRunReading::showing(run_in(ran_in), remotes());
            let answers = ServiceAnswers {
                pull_requests: None,
                ci_runs: Some(reading),
            };
            matched(&answers, "octocat").ci_run.is_some()
        };

        assert!(shown(Some(repository("OCTOCAT"))));
        assert!(shown(None));
        assert!(!shown(Some(repository("fork"))));
    }

    #[test]
    fn each_remote_is_told_with_the_owner_its_pushes_land_under_today() {
        let mut reading = PullRequestReading::showing(Vec::new(), remotes());
        reading.remotes.push(GitRemote {
            name: "folder".to_owned(),
            url: "/repos/app.git".to_owned(),
            push_url: None,
        });
        reading
            .current_repositories
            .insert("git@github.com:fork/app.git".to_owned(), repository("acme"));
        let answers = ServiceAnswers {
            pull_requests: Some(reading),
            ci_runs: None,
        };

        let services = match_branches(
            &answers,
            &HashMap::new(),
            &HashMap::new(),
            &MergedHeads::default(),
        );

        let owners = [("octocat", "octocat"), ("fork", "acme")]
            .map(|(remote, owner)| (remote.to_owned(), owner.to_owned()));
        assert_eq!(services.pushed_owners, HashMap::from(owners));
    }
}
