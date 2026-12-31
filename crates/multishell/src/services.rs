//! What each project's pull request host and CI service last said, asked from
//! this machine whichever the project is on. See docs/design/services/reads.md.

mod ci_failures;
mod ci_note;
mod ci_page;
mod connection;
mod glyphs;
mod landed_pull_request;
mod marks;
mod merge_path;
pub(crate) mod merging;
mod new_pull_request;
mod opened_ci_runs;
mod page_readings;
mod pending_merge;
mod pull_request_feedback;
mod pull_request_note;
mod pull_request_page;
#[cfg(test)]
pub(crate) mod samples;
pub(crate) mod send_ci_failures;
pub(crate) mod send_pull_request_feedback;
#[cfg(test)]
pub(crate) mod sending_page_for_test;
mod web_pages;
mod wording;

use std::collections::HashMap;
use std::time::SystemTime;

use gpui::{App, Global};
use multishell_core::model::project::ProjectId;
use multishell_core::model::settings::ServiceIntegration;
use multishell_core::model::worktree::Worktree;
use multishell_services::{
    BranchServices, ProjectServices, PullRequest, ServiceStanding, ToolAbilities,
};

use crate::unlisted::forget_gone;
use crate::words::t;
use crate::workspace_state::listed_project;

pub(crate) use ci_failures::{CiFailure, CiFailurePlace, ci_failures, ci_failures_offer};
pub(crate) use ci_page::{
    CiPage, ci_page, earlier_ci_runs, offers_ci_page, run_details_problem, run_history_problem,
};
#[cfg(test)]
pub(crate) use connection::start_for_test;
pub(crate) use connection::{connection, is_stood_in_for, stand_in, start};
pub(crate) use glyphs::{ci_run_glyph, ci_run_glyph_dimmed, merge_step_glyph, pull_request_glyph};
pub(crate) use landed_pull_request::landed_pull_request;
pub(crate) use marks::{PullRequestMark, ServiceMarks, ci_run_color};
pub(crate) use merge_path::{
    MergeAction, MergePath, MergePathEnd, MergeStep, MergeStepKind, check_name, merge_path,
    spoken_check,
};
pub(crate) use merging::{is_cancelling_auto_merge, pending_merge, perform_merge_action};
pub(crate) use new_pull_request::create_pull_request;
pub(crate) use opened_ci_runs::{
    OpenedCiRuns, close_ci_runs, is_ci_run_opened, opened_ci_runs, toggle_opened_ci_run,
};
pub(crate) use page_readings::{
    failure_report_of, forget_pages_but, hear_ci_page, hear_pull_request_page, workflows_of,
};
pub(crate) use pending_merge::{MergeFormContent, PendingMerge, method_name};
pub(crate) use pull_request_feedback::{feedback_offer, thread_item};
pub(crate) use pull_request_page::{
    PullRequestPage, offers_pull_request_page, pull_request_notes, pull_request_page,
};
#[cfg(test)]
pub(crate) use samples::hear_branch_for_test;
#[cfg(test)]
pub(crate) use web_pages::asked_pages_for_test;
pub(crate) use web_pages::{
    PullRequestOffer, is_web_address, open_ci_job, open_ci_run, open_page, open_pull_request,
    pull_request_offer, trunk_or_usual,
};
pub(crate) use wording::{
    ServiceWords, ci_status_text, pull_request_state_text, run_headline, run_start_text,
    spoken_ci_status,
};

#[derive(Default)]
pub(crate) struct Services {
    tools: ToolAbilities,
    by_project: HashMap<ProjectId, ProjectServices>,
}

impl Global for Services {}

pub(crate) fn hear_tools(tools: ToolAbilities, cx: &mut App) {
    cx.default_global::<Services>().tools = tools;
}

/// Those installed on this machine, whichever one a project is on.
fn tool_abilities(cx: &App) -> ToolAbilities {
    cx.try_global::<Services>()
        .map(|services| services.tools)
        .unwrap_or_default()
}

pub(crate) fn hear(project: ProjectId, services: ProjectServices, cx: &mut App) {
    let heard = cx.default_global::<Services>();
    heard.by_project.insert(project, services);
    merging::weigh_merges(cx);
}

pub(crate) fn forget_projects_but(is_listed: impl Fn(&ProjectId) -> bool, cx: &mut App) {
    forget_gone(
        |services: &Services| !services.by_project.keys().all(&is_listed),
        |services| services.by_project.retain(|project, _| is_listed(project)),
        cx,
    );
}

fn heard_of_project<'a>(project: &ProjectId, cx: &'a App) -> Option<&'a ProjectServices> {
    cx.try_global::<Services>()?.by_project.get(project)
}

/// `None` until its project's first scan, and for a detached one.
pub(crate) fn of_worktree<'a>(worktree: &Worktree, cx: &'a App) -> Option<&'a BranchServices> {
    heard_of_project(&worktree.project_id, cx)?
        .branches
        .get(worktree.branch.as_ref()?)
}

/// The commit its branch was at in the last scan.
pub(crate) fn local_tip_of<'a>(worktree: &Worktree, cx: &'a App) -> Option<&'a str> {
    of_worktree(worktree, cx)?.local_tip.as_deref()
}

/// As the services last answered, whether or not a page shows it.
fn heard_pull_request<'a>(worktree: &Worktree, cx: &'a App) -> Option<&'a PullRequest> {
    of_worktree(worktree, cx)?.pull_request.as_ref()
}

pub(crate) fn marks_of(worktree: &Worktree, cx: &App) -> ServiceMarks {
    of_worktree(worktree, cx)
        .map(ServiceMarks::of)
        .unwrap_or_default()
}

pub(crate) fn words_of(worktree: &Worktree, cx: &App) -> Option<ServiceWords> {
    ServiceWords::of(of_worktree(worktree, cx)?, SystemTime::now())
}

/// Why nothing is read of the project, for its Integrations page; `None`
/// where nothing says so.
pub(crate) fn repository_fit_caption(
    project: &ProjectId,
    integration: ServiceIntegration,
    cx: &App,
) -> Option<String> {
    let services = heard_of_project(project, cx)?;
    let state = match integration {
        ServiceIntegration::GitHub => services.pull_request_host,
        ServiceIntegration::CircleCi => services.ci_service,
    }?;
    let service = service_name(integration);
    match state.standing {
        ServiceStanding::Read => None,
        ServiceStanding::NotHosted => Some(t!("integrations-not-hosted", service = service)),
        ServiceStanding::NotConfigured => {
            Some(t!("integrations-not-configured", service = service))
        }
    }
}

fn is_turned_on(integration: ServiceIntegration, project: &ProjectId, cx: &App) -> bool {
    listed_project(project, cx).is_some_and(|project| project.settings.enables(integration))
}

pub(crate) fn service_name(integration: ServiceIntegration) -> &'static str {
    match integration {
        ServiceIntegration::CircleCi => "CircleCI",
        ServiceIntegration::GitHub => "GitHub",
    }
}

#[cfg(test)]
pub(crate) const EVERY_TOOL: ToolAbilities = ToolAbilities {
    is_pull_request_host_installed: true,
    can_read_ci_runs: true,
};

#[cfg(test)]
mod tests {
    use std::path::Path;

    use multishell_services::ServiceState;

    use super::*;

    fn state(standing: ServiceStanding) -> Option<ServiceState> {
        Some(ServiceState {
            has_answered: false,
            standing,
        })
    }

    #[test]
    fn the_integrations_page_says_why_a_repository_is_not_read_and_nothing_where_it_is() {
        let project = ProjectId::new("/code/widgets");
        let caption = |pull_request_host, ci_service, integration| {
            let cx = gpui::TestAppContext::single();
            cx.update(|cx| {
                let services = ProjectServices {
                    pull_request_host: state(pull_request_host),
                    ci_service: state(ci_service),
                    ..ProjectServices::default()
                };
                hear(project.clone(), services, cx);
                repository_fit_caption(&project, integration, cx)
            })
        };
        use ServiceStanding::{NotConfigured, NotHosted, Read};

        assert_eq!(
            caption(NotHosted, Read, ServiceIntegration::GitHub).as_deref(),
            Some("This repository is not on GitHub, so nothing is read.")
        );
        assert_eq!(caption(NotHosted, Read, ServiceIntegration::CircleCi), None);
        assert_eq!(
            caption(Read, NotConfigured, ServiceIntegration::CircleCi).as_deref(),
            Some("This repository has no CircleCI configuration, so no runs are read.")
        );
    }

    #[test]
    fn a_worktree_has_the_services_of_the_branch_it_has_out_until_its_project_goes() {
        let project = ProjectId::new("/code/widgets");
        let mut worktree = Worktree::new(
            Path::new("/code/widgets-feat"),
            project.clone(),
            "abc".to_owned(),
        );
        worktree.branch = Some("feat".to_owned());
        let services = ProjectServices {
            branches: [("feat".to_owned(), BranchServices::default())].into(),
            ..ProjectServices::default()
        };
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            hear(project, services, cx);
            assert!(of_worktree(&worktree, cx).is_some());
            worktree.branch = Some("other".to_owned());
            assert!(of_worktree(&worktree, cx).is_none());

            worktree.branch = Some("feat".to_owned());
            forget_projects_but(|_| false, cx);
            assert!(of_worktree(&worktree, cx).is_none());
        });
    }
}
