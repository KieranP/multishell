//! What the panel's CI page shows for a worktree, and what it says of one with
//! no run to show. See Docs/design/services/marks-and-pages.md.

use std::path::Path;

use gpui::App;
use multishell_core::model::settings::ServiceIntegration;
use multishell_core::model::worktree::Worktree;
use multishell_daemon::{CiRun, ServiceReadSource, ServiceStanding};

use super::page_readings::{ci_history_of, details_of};
use super::wording::failure_text;
use super::{heard_of_project, is_turned_on, of_worktree, service_name};
use crate::words::t;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CiPage<'a> {
    NoRuns,
    /// A detached head or a bare repository: no branch to have run.
    NotApplicable,
    NotConfigured,
    NotHosted,
    NotPushed,
    /// Still asking, or the read failed, and why.
    NotRead {
        problem: Option<String>,
    },
    Run(&'a CiRun),
    TurnedOff,
}

/// Its tab shows wherever the project's host has a CI service's tool that can
/// read runs, turned on for the project or not.
pub(crate) fn offers_ci_page(project: &Path, cx: &App) -> bool {
    heard_of_project(project, cx).is_some_and(|it| it.can_read_ci_runs)
}

pub(crate) fn ci_page<'a>(worktree: &Worktree, cx: &'a App) -> CiPage<'a> {
    let project = &worktree.project_id;
    if !is_turned_on(ServiceIntegration::CircleCi, project, cx) {
        return CiPage::TurnedOff;
    }
    let reading = heard_of_project(project, cx).and_then(|it| it.ci_runs);
    match reading.map(|it| it.standing) {
        Some(ServiceStanding::NotConfigured) => return CiPage::NotConfigured,
        Some(ServiceStanding::NotHosted) => return CiPage::NotHosted,
        Some(ServiceStanding::Read) | None => {}
    }
    if worktree.branch.is_none() || worktree.is_bare {
        return CiPage::NotApplicable;
    }
    let Some(services) = of_worktree(worktree, cx) else {
        return CiPage::NotRead { problem: None };
    };
    if services.upstream.is_none() {
        return CiPage::NotPushed;
    }
    if let Some(run) = services.newest_run(ci_history_of(worktree, cx)) {
        return CiPage::Run(run);
    }
    if reading.is_some_and(|it| it.has_answered) {
        return CiPage::NoRuns;
    }
    let problem = services
        .read_problem
        .as_ref()
        .filter(|it| it.source == ServiceReadSource::CiRuns);
    CiPage::NotRead {
        problem: problem.map(|it| failure_text(&it.failure, it.integration)),
    }
}

/// The branch's runs before the one the page shows, newest first.
pub(crate) fn earlier_ci_runs<'a>(worktree: &Worktree, cx: &'a App) -> Vec<&'a CiRun> {
    of_worktree(worktree, cx)
        .map(|it| it.earlier_runs(ci_history_of(worktree, cx)))
        .unwrap_or_default()
}

impl CiPage<'_> {
    /// A title and what would change it; `None` where there is a run to show.
    pub(crate) fn empty_words(&self) -> Option<(String, Option<String>)> {
        let words = match self {
            CiPage::Run(_) => return None,
            CiPage::NoRuns => (t!("panel-no-runs"), None),
            CiPage::NotApplicable => (t!("panel-ci-not-applicable"), None),
            CiPage::NotConfigured => (t!("panel-ci-not-configured"), None),
            CiPage::NotHosted => {
                let service = service_name(ServiceIntegration::CircleCi);
                (t!("services-not-hosted", service = service), None)
            }
            CiPage::NotPushed => (t!("panel-not-pushed"), None),
            CiPage::NotRead { problem } => (t!("panel-not-read"), problem.clone()),
            CiPage::TurnedOff => (t!("panel-ci-off"), Some(t!("panel-turned-off-detail"))),
        };
        Some(words)
    }
}

/// Why the run's workflows or report may be out of date, or are not there.
pub(crate) fn run_details_problem(run: &CiRun, worktree: &Worktree, cx: &App) -> Option<String> {
    let details = details_of(run, worktree, cx)?;
    let report_failure = details.report_failure.as_ref();
    let failure = details
        .failure
        .as_ref()
        .or(report_failure.filter(|_| run.has_failure_report()))?;
    Some(failure_text(failure, ServiceIntegration::CircleCi))
}

/// Why the page's runs may not be the branch's last.
pub(crate) fn run_history_problem(worktree: &Worktree, cx: &App) -> Option<String> {
    let services = of_worktree(worktree, cx)?;
    let history = ci_history_of(worktree, cx).filter(|it| it.is_of(services))?;
    let failure = history.failure.as_ref()?;
    Some(failure_text(failure, ServiceIntegration::CircleCi))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    use gpui::TestAppContext;
    use multishell_core::model::settings::ProjectSettings;
    use multishell_core::store::{StateFile, WorkspaceStore};
    use multishell_daemon::{
        BranchServices, BranchUpstream, CiFailureReport, CiPageReading, CiRunDetails, CiRunHistory,
        CiRunStatus, ProjectServices, ServiceReadFailure, ServiceReadProblem, ServiceReading,
    };

    use super::super::samples::{ci_job, ci_run, ci_run_details};
    use super::super::{failure_report_of, hear, hear_ci_page, workflows_of};
    use super::*;
    use crate::workspace_state::{change, set_store_for_test};

    const PROJECT: &str = "/code/widgets";
    const ANSWERED: ServiceReading = ServiceReading {
        integration: ServiceIntegration::CircleCi,
        has_answered: true,
        standing: ServiceStanding::Read,
    };
    const UNANSWERED: ServiceReading = ServiceReading {
        has_answered: false,
        ..ANSWERED
    };

    struct Project {
        cx: TestAppContext,
        worktree: Worktree,
        _folder: tempfile::TempDir,
    }

    fn project(branch: Option<&str>) -> Project {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let repository = Path::new(PROJECT);
        store.add_project(repository, None);
        let mut worktree = Worktree::new(
            Path::new("/code/widgets-feat"),
            repository.to_path_buf(),
            "abc".to_owned(),
        );
        worktree.branch = branch.map(str::to_owned);
        store.replace_worktrees(vec![worktree.clone()], repository, &BTreeSet::new());
        let cx = TestAppContext::single();
        cx.update(|cx| set_store_for_test(store, cx));
        Project {
            cx,
            worktree,
            _folder: folder,
        }
    }

    impl Project {
        fn hear(&self, reading: ServiceReading, services: BranchServices) {
            let branch = self.worktree.branch.clone();
            let heard = ProjectServices {
                can_read_ci_runs: true,
                ci_runs: Some(reading),
                branches: branch.map(|it| (it, services)).into_iter().collect(),
                ..ProjectServices::default()
            };
            self.cx.update(|cx| hear(PathBuf::from(PROJECT), heard, cx));
        }

        fn words(&self) -> Option<(String, Option<String>)> {
            self.cx
                .update(|cx| ci_page(&self.worktree, cx).empty_words())
        }

        fn title(&self) -> String {
            self.words().unwrap().0
        }
    }

    fn pushed() -> BranchServices {
        BranchServices {
            upstream: Some(BranchUpstream {
                remote: "origin".to_owned(),
                branch: "feat".to_owned(),
                tip: Some("abc".to_owned()),
            }),
            ..BranchServices::default()
        }
    }

    fn with_a_run() -> BranchServices {
        BranchServices {
            ci_run: Some(ci_run("abc1234", CiRunStatus::Failed)),
            ..pushed()
        }
    }

    fn logged_out(source: ServiceReadSource) -> Option<ServiceReadProblem> {
        Some(ServiceReadProblem {
            source,
            integration: ServiceIntegration::CircleCi,
            failure: ServiceReadFailure::LoggedOut,
            answer_age: None,
        })
    }

    #[test]
    fn a_branch_with_no_run_says_whether_it_was_pushed_and_whether_the_service_answered() {
        let project = project(Some("feat"));

        project.hear(ANSWERED, BranchServices::default());
        assert_eq!(
            project.title(),
            "Nothing runs on a branch until it is pushed."
        );
        project.hear(ANSWERED, pushed());
        assert_eq!(project.title(), "No runs of this branch");
        project.hear(UNANSWERED, pushed());
        assert_eq!(project.title(), "Not read yet");
        project.hear(ANSWERED, with_a_run());
        assert_eq!(project.words(), None);
    }

    #[test]
    fn a_detached_head_says_it_has_none_before_any_read() {
        let project = project(None);
        project.hear(UNANSWERED, BranchServices::default());

        assert_eq!(project.title(), "A worktree with no branch has no runs");
    }

    #[test]
    fn a_branch_before_its_projects_first_scan_is_not_said_to_be_unpushed() {
        let project = project(Some("feat"));

        assert_eq!(project.words(), Some(("Not read yet".to_owned(), None)));
    }

    #[test]
    fn one_not_read_says_why_only_of_the_runs_own_read() {
        let project = project(Some("feat"));
        let detail = |source| {
            let services = BranchServices {
                read_problem: logged_out(source),
                ..pushed()
            };
            project.hear(UNANSWERED, services);
            project.words().unwrap().1
        };

        assert_eq!(
            detail(ServiceReadSource::CiRuns).as_deref(),
            Some("CircleCI is not logged in")
        );
        assert_eq!(detail(ServiceReadSource::PullRequests), None);
    }

    #[test]
    fn a_repository_unconfigured_elsewhere_or_turned_off_says_so_over_a_run_it_had() {
        let project = project(Some("feat"));
        let title_where = |standing| {
            let reading = ServiceReading {
                standing,
                ..ANSWERED
            };
            project.hear(reading, with_a_run());
            project.title()
        };

        assert_eq!(
            title_where(ServiceStanding::NotConfigured),
            "This repository does not use a supported CI."
        );
        assert_eq!(
            title_where(ServiceStanding::NotHosted),
            "This repository is not on CircleCI"
        );
        project.cx.update(|cx| {
            let mut settings = ProjectSettings::default();
            settings.set_integration(ServiceIntegration::CircleCi, false);
            change(cx, |store| {
                store.set_project_settings(Path::new(PROJECT), settings);
            });
        });
        assert_eq!(project.title(), "CI is turned off for this project");
    }

    #[test]
    fn a_runs_workflows_and_their_failed_read_are_never_shown_for_another_run() {
        let project = project(Some("feat"));
        let shown_after_hearing_of = |run: &str| {
            let details = CiRunDetails {
                run: run.to_owned(),
                failure: Some(ServiceReadFailure::TimedOut),
                ..ci_run_details(vec![ci_job("test", CiRunStatus::Failed)])
            };
            let reading = CiPageReading {
                details: vec![details],
                ..CiPageReading::default()
            };
            let shown = ci_run("abc1234", CiRunStatus::Failed);
            project.cx.update(|cx| {
                hear_ci_page(project.worktree.id().clone(), reading, cx);
                let workflows = workflows_of(&shown, &project.worktree, cx).len();
                let problem = run_details_problem(&shown, &project.worktree, cx);
                (workflows, problem)
            })
        };

        let problem = Some("It did not answer in time.".to_owned());
        assert_eq!(shown_after_hearing_of("r1"), (1, problem));
        assert_eq!(shown_after_hearing_of("r0"), (0, None));
    }

    #[test]
    fn a_report_and_its_failed_read_are_shown_only_once_the_run_has_ended_failed() {
        let project = project(Some("feat"));
        let details = CiRunDetails {
            report: Some(CiFailureReport::default()),
            report_failure: Some(ServiceReadFailure::TimedOut),
            ..ci_run_details(Vec::new())
        };
        let reading = CiPageReading {
            details: vec![details],
            ..CiPageReading::default()
        };
        let shown = |status, is_finished| {
            let run = CiRun {
                is_finished,
                ..ci_run("abc1234", status)
            };
            project.cx.update(|cx| {
                hear_ci_page(project.worktree.id().clone(), reading.clone(), cx);
                let has_report = failure_report_of(&run, &project.worktree, cx).is_some();
                let has_problem = run_details_problem(&run, &project.worktree, cx).is_some();
                (has_report, has_problem)
            })
        };

        assert_eq!(shown(CiRunStatus::Failed, true), (true, true));
        assert_eq!(shown(CiRunStatus::Failed, false), (false, false));
        assert_eq!(shown(CiRunStatus::Passed, true), (false, false));
    }

    fn history(runs: &[&str], failure: Option<ServiceReadFailure>) -> CiRunHistory {
        let run = |id: &&str| CiRun {
            id: (*id).to_owned(),
            ..ci_run("abc1234", CiRunStatus::Passed)
        };
        CiRunHistory {
            branch: "feat".to_owned(),
            runs: runs.iter().map(run).collect(),
            failure,
            asked_for_run: Some("r1".to_owned()),
        }
    }

    /// The run the card shows, the earlier ones and the note under them.
    fn shown_with(project: &Project, history: CiRunHistory) -> (String, Vec<String>, String) {
        let reading = CiPageReading {
            history: Some(history),
            ..CiPageReading::default()
        };
        project.cx.update(|cx| {
            hear_ci_page(project.worktree.id().clone(), reading, cx);
            let CiPage::Run(newest) = ci_page(&project.worktree, cx) else {
                panic!("a run is shown");
            };
            let earlier = earlier_ci_runs(&project.worktree, cx);
            (
                newest.id.clone(),
                earlier.into_iter().map(|it| it.id.clone()).collect(),
                run_history_problem(&project.worktree, cx).unwrap_or_default(),
            )
        })
    }

    #[test]
    fn the_card_shows_the_lists_newest_where_the_row_has_none_newer() {
        let project = project(Some("feat"));
        project.hear(ANSWERED, with_a_run());

        let (newest, earlier, note) = shown_with(&project, history(&["r2", "r1", "r0"], None));

        assert_eq!((newest.as_str(), note.as_str()), ("r2", ""));
        assert_eq!(earlier, ["r1", "r0"]);
    }

    #[test]
    fn the_card_keeps_the_rows_run_over_a_list_that_failed_to_read_and_says_why() {
        let project = project(Some("feat"));
        project.hear(ANSWERED, with_a_run());

        let failed = history(&["r9", "r0"], Some(ServiceReadFailure::LoggedOut));
        let (newest, earlier, note) = shown_with(&project, failed);

        assert_eq!(newest, "r1");
        assert_eq!(earlier, ["r9", "r0"]);
        assert_eq!(note, "CircleCI is not logged in");
    }

    #[test]
    fn a_listed_run_is_shown_before_the_projects_own_read_has_answered() {
        let project = project(Some("feat"));
        project.hear(UNANSWERED, pushed());

        let (newest, earlier, _) = shown_with(&project, history(&["r2"], None));

        assert_eq!((newest.as_str(), earlier.len()), ("r2", 0));
    }

    #[test]
    fn a_failed_list_of_the_branch_followed_before_is_not_noted() {
        let project = project(Some("feat"));
        project.hear(ANSWERED, with_a_run());
        let of_another = CiRunHistory {
            branch: "other".to_owned(),
            ..history(&["r9"], Some(ServiceReadFailure::LoggedOut))
        };

        assert_eq!(
            shown_with(&project, of_another),
            ("r1".to_owned(), Vec::new(), String::new())
        );
    }
}
