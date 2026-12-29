//! What the panel's pull request page shows for a worktree, and what it says of
//! one with none to show. See docs/design/services/marks-and-pages.md.

use std::time::SystemTime;

use gpui::App;
use multishell_core::model::settings::ServiceIntegration;
use multishell_core::model::worktree::Worktree;
use multishell_services::{PullRequest, ServiceReadSource, ServiceStanding};

use super::merge_path::MergePath;
use super::page_readings::threads_of;
use super::web_pages::{can_head_pull_request, trunk_or_usual};
use super::wording::{failure_text, outgrown_text, read_problem_text};
use super::{heard_of_project, is_turned_on, of_worktree, tool_abilities};
use crate::words::t;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PullRequestPage<'a> {
    /// Create pushes first where the remote lacks the branch.
    NoPullRequest {
        is_pushed: bool,
    },
    /// A detached head or a bare repository: no branch to head one.
    NotApplicable,
    NotHosted,
    /// Still asking, or the read failed, and why.
    NotRead {
        problem: Option<String>,
    },
    PullRequest {
        shown: &'a PullRequest,
        is_outgrown: bool,
    },
    Trunk,
    TurnedOff,
}

/// Its tab shows wherever a pull request host's tool is installed, turned on for the project
/// or not and before its first scan.
pub(crate) fn offers_pull_request_page(cx: &App) -> bool {
    tool_abilities(cx).is_pull_request_host_installed
}

pub(crate) fn pull_request_page<'a>(worktree: &Worktree, cx: &'a App) -> PullRequestPage<'a> {
    if !is_turned_on(ServiceIntegration::GitHub, &worktree.project_id, cx) {
        return PullRequestPage::TurnedOff;
    }
    let host = heard_of_project(&worktree.project_id, cx).and_then(|it| it.pull_request_host);
    if host.is_some_and(|it| it.standing == ServiceStanding::NotHosted) {
        return PullRequestPage::NotHosted;
    }
    let services = of_worktree(worktree, cx);
    if let Some((services, shown)) = services.and_then(|it| Some((it, it.pull_request.as_ref()?))) {
        return PullRequestPage::PullRequest {
            shown,
            is_outgrown: services.is_pull_request_outgrown,
        };
    }
    if worktree.branch.is_none() || worktree.is_bare {
        return PullRequestPage::NotApplicable;
    }
    if !can_head_pull_request(worktree, &trunk_or_usual(&worktree.project_id, cx)) {
        return PullRequestPage::Trunk;
    }
    if !host.is_some_and(|it| it.has_answered) {
        let problem = services
            .and_then(|it| it.read_problem.as_ref())
            .filter(|it| it.source == ServiceReadSource::PullRequests);
        return PullRequestPage::NotRead {
            problem: problem.map(|it| failure_text(&it.failure, it.source.integration())),
        };
    }
    let upstream = services.and_then(|it| it.upstream.as_ref());
    PullRequestPage::NoPullRequest {
        is_pushed: upstream.is_some_and(|it| it.tip.is_some()),
    }
}

impl PullRequestPage<'_> {
    /// A title and what would change it; `None` where there is one to show.
    pub(crate) fn empty_words(&self) -> Option<(String, Option<String>)> {
        let words = match self {
            PullRequestPage::PullRequest { .. } => return None,
            PullRequestPage::NoPullRequest { is_pushed } => {
                let detail = match is_pushed {
                    true => t!("panel-no-pull-request-pushed"),
                    false => t!("panel-no-pull-request-unpushed"),
                };
                (t!("panel-no-pull-request"), Some(detail))
            }
            PullRequestPage::NotApplicable => (t!("panel-pull-request-not-applicable"), None),
            PullRequestPage::NotHosted => (t!("panel-not-hosted"), None),
            PullRequestPage::NotRead { problem } => (t!("panel-not-read"), problem.clone()),
            PullRequestPage::Trunk => (t!("panel-pull-request-trunk"), None),
            PullRequestPage::TurnedOff => (
                t!("panel-pull-requests-off"),
                Some(t!("panel-turned-off-detail")),
            ),
        };
        Some(words)
    }
}

/// What is said under the card, in order. A failed read of the runs is their
/// own page's to say.
pub(crate) fn pull_request_notes(
    path: &MergePath<'_>,
    worktree: &Worktree,
    cx: &App,
) -> Vec<String> {
    let Some(services) = of_worktree(worktree, cx) else {
        return Vec::new();
    };
    let outgrown = services
        .pull_request
        .as_ref()
        .filter(|_| services.is_pull_request_outgrown)
        .map(outgrown_text);
    let stale_list = services
        .read_problem
        .as_ref()
        .filter(|it| it.source == ServiceReadSource::PullRequests)
        .map(|it| read_problem_text(it, SystemTime::now()));
    let threads = services
        .pull_request
        .as_ref()
        .and_then(|it| threads_of(it, worktree, cx)?.threads.failure.as_ref())
        .map(|it| failure_text(it, ServiceIntegration::GitHub))
        .map(|reason| t!("panel-threads-not-read", reason = reason));
    [outgrown, stale_list, path.stale_checks_note(), threads]
        .into_iter()
        .flatten()
        .collect()
}

#[cfg(test)]
mod tests {
    use multishell_core::model::project::ProjectId;

    use multishell_core::model::settings::ProjectSettings;
    use multishell_git::BranchUpstream;
    use multishell_services::{
        BranchServices, CiRunStatus, LastRead, ProjectServices, PullRequestChecks,
        PullRequestPageReading, PullRequestState, ReviewThreads, ServiceReadFailure, ServiceState,
    };

    use super::super::samples::{ANSWERED, PROJECT, Project, check, logged_out, pull_request};
    use super::super::{hear_pull_request_page, merge_path};
    use super::*;
    use crate::workspace_state::change;

    fn hear_list(project: &Project, host: Option<ServiceState>, services: BranchServices) {
        let of_project = ProjectServices {
            pull_request_host: host,
            ..ProjectServices::default()
        };
        project.hear(of_project, services);
    }

    fn page<R>(project: &Project, read: impl FnOnce(PullRequestPage<'_>) -> R) -> R {
        project
            .cx
            .update(|cx| read(pull_request_page(&project.worktree, cx)))
    }

    fn title(project: &Project) -> String {
        page(project, |page| page.empty_words().unwrap().0)
    }

    #[test]
    fn a_branch_with_none_says_whether_the_remote_has_it() {
        let project = Project::on(Some("feat"));
        let detail = |upstream| {
            let services = BranchServices {
                upstream,
                ..BranchServices::default()
            };
            hear_list(&project, Some(ANSWERED), services);
            page(&project, |page| page.empty_words().unwrap().1.unwrap())
        };
        let upstream = |tip: Option<&str>| {
            Some(BranchUpstream {
                remote: "origin".to_owned(),
                branch: "feat".to_owned(),
                tip: tip.map(str::to_owned),
            })
        };

        let unpushed = "The remote has no copy of this branch yet. \
                        Create Pull Request asks before it pushes.";
        assert_eq!(
            detail(upstream(Some("abc"))),
            "This branch is pushed and has no pull request yet."
        );
        assert_eq!(detail(upstream(None)), unpushed);
        assert_eq!(detail(None), unpushed);
    }

    #[test]
    fn the_trunk_and_a_detached_head_say_they_have_none_before_any_read() {
        let trunk = Project::on(Some("main"));
        hear_list(&trunk, None, BranchServices::default());
        let detached = Project::on(None);
        hear_list(&detached, None, BranchServices::default());

        assert_eq!(title(&trunk), "The trunk has no pull request");
        assert_eq!(
            title(&detached),
            "A worktree with no branch has no pull request"
        );
    }

    #[test]
    fn one_not_read_says_why_only_of_the_pull_requests_own_read() {
        let project = Project::on(Some("feat"));
        let detail = |source| {
            let services = BranchServices {
                read_problem: logged_out(source),
                ..BranchServices::default()
            };
            let unread = ServiceState {
                has_answered: false,
                ..ANSWERED
            };
            hear_list(&project, Some(unread), services);
            page(&project, |page| page.empty_words().unwrap())
        };
        let title = "Not read yet".to_owned();

        assert_eq!(
            detail(ServiceReadSource::PullRequests),
            (title.clone(), Some("GitHub is not logged in".to_owned()))
        );
        assert_eq!(detail(ServiceReadSource::CiRuns), (title, None));
    }

    #[test]
    fn a_repository_elsewhere_or_turned_off_says_so_over_a_pull_request_it_had() {
        let project = Project::on(Some("feat"));
        let shown = BranchServices {
            pull_request: Some(pull_request(7, PullRequestState::Open)),
            ..BranchServices::default()
        };
        hear_list(&project, Some(ANSWERED), shown.clone());
        assert!(page(&project, |page| page.empty_words().is_none()));

        let not_hosted = ServiceState {
            standing: ServiceStanding::NotHosted,
            ..ANSWERED
        };
        hear_list(&project, Some(not_hosted), shown);
        assert_eq!(
            title(&project),
            "This repository is not on a pull request host"
        );

        project.cx.update(|cx| {
            let mut settings = ProjectSettings::default();
            settings.set_integration(ServiceIntegration::GitHub, false);
            change(cx, |store| {
                store.set_project_settings(&ProjectId::new(PROJECT), settings);
            });
        });
        assert_eq!(
            title(&project),
            "Pull requests are turned off for this project"
        );
    }

    fn notes_of(project: &Project) -> Vec<String> {
        project.cx.update(|cx| {
            let PullRequestPage::PullRequest { shown, is_outgrown } =
                pull_request_page(&project.worktree, cx)
            else {
                panic!("no pull request shows");
            };
            let path = merge_path(shown, &project.worktree, is_outgrown, cx);
            pull_request_notes(&path, &project.worktree, cx)
        })
    }

    #[test]
    fn the_pages_own_failed_reads_are_noted_for_the_head_and_pull_request_they_are_of() {
        let project = Project::on(Some("feat"));
        let shown = BranchServices {
            pull_request: Some(pull_request(7, PullRequestState::Open)),
            ..BranchServices::default()
        };
        hear_list(&project, Some(ANSWERED), shown);
        let failure = ServiceReadFailure::TimedOut;
        let notes = |pull_request: u64, head_commit: &str| {
            let reading = PullRequestPageReading {
                checks: Some(PullRequestChecks {
                    pull_request,
                    head_commit: head_commit.to_owned(),
                    checks: LastRead {
                        answer: Some(vec![check("build", CiRunStatus::Passed, true)]),
                        failure: Some(failure.clone()),
                    },
                }),
                threads: Some(ReviewThreads {
                    pull_request,
                    threads: Err(failure.clone()).into(),
                }),
            };
            let worktree = project.worktree.id().clone();
            project
                .cx
                .update(|cx| hear_pull_request_page(worktree, reading, cx));
            notes_of(&project)
        };

        let stale = "The checks shown may be out of date. Last read: It did not answer in time.";
        let threads = "Review comments not read: It did not answer in time.";
        assert_eq!(notes(7, "abc1234"), [stale, threads]);
        assert_eq!(notes(7, "def5678"), [threads]);
        assert!(notes(6, "abc1234").is_empty());
    }

    #[test]
    fn the_notes_are_the_commits_since_the_merge_then_the_lists_failed_read() {
        let project = Project::on(Some("feat"));
        let notes = |source| {
            let services = BranchServices {
                pull_request: Some(pull_request(7, PullRequestState::Merged)),
                is_pull_request_outgrown: true,
                read_problem: logged_out(source),
                ..BranchServices::default()
            };
            hear_list(&project, Some(ANSWERED), services);
            notes_of(&project)
        };
        let outgrown = "#7 was merged before this branch's last commits";

        assert_eq!(
            notes(ServiceReadSource::PullRequests),
            [outgrown, "Not read yet: GitHub is not logged in"]
        );
        assert_eq!(notes(ServiceReadSource::CiRuns), [outgrown]);
    }
}
