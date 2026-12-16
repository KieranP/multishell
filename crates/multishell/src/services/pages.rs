//! Opening a worktree's pull request or CI run on its service's site, always on
//! this desktop. See Docs/design/services/marks-and-pages.md.

use gpui::App;
use multishell_core::model::settings::ServiceIntegration;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_daemon::{
    ClientError, PullRequest, PullRequestState, ServiceReadFailure, ServiceStanding, ServiceWebPage,
};

use super::wording::failure_text;
use super::{heard_of_project, of_worktree, service_name};
use crate::git_state::trunk_of;
use crate::hosts::Hosts;
use crate::platform::open_url;
use crate::words::t;
use crate::workspace::alert_in_main_window;
use crate::workspace_state::saved_workspace;

/// Stands in for a trunk not yet or never found.
const USUAL_TRUNK: &str = "main";

/// What the menu's Open Pull Request opens. `None` until the host has answered,
/// for the trunk, and for a closed one, as the host takes a new one from the branch.
pub(crate) fn openable_pull_request<'a>(
    worktree: &Worktree,
    cx: &'a App,
) -> Option<&'a PullRequest> {
    let reading = heard_of_project(&worktree.project_id, cx)?.pull_requests?;
    if !reading.has_answered
        || reading.standing == ServiceStanding::NotHosted
        || !can_head_pull_request(worktree, trunk_of(&worktree.project_id, cx))
    {
        return None;
    }
    of_worktree(worktree, cx)?
        .pull_request
        .as_ref()
        .filter(|it| it.state != PullRequestState::Closed)
}

/// Never the trunk, a detached head or a bare repository.
fn can_head_pull_request(worktree: &Worktree, trunk: Option<&str>) -> bool {
    !worktree.is_bare
        && worktree
            .branch
            .as_deref()
            .is_some_and(|branch| branch != trunk.unwrap_or(USUAL_TRUNK))
}

pub(crate) fn open_pull_request(worktree: &WorktreeId, cx: &mut App) {
    let shown = saved_workspace(cx)
        .and_then(|workspace| workspace.worktree(worktree))
        .and_then(|worktree| of_worktree(worktree, cx)?.pull_request.as_ref());
    if let Some(page) = shown.map(|it| it.url.clone()) {
        open_page(&page, ServiceIntegration::GitHub, cx);
    }
}

/// The branch's newest run, whose address the host's own tool is asked for.
pub(crate) fn open_ci_run(worktree: &WorktreeId, cx: &mut App) {
    let integration = ServiceIntegration::CircleCi;
    let Some(entry) = saved_workspace(cx).and_then(|workspace| workspace.worktree(worktree)) else {
        return;
    };
    let Some(upstream) = of_worktree(entry, cx).and_then(|it| it.upstream.as_ref()) else {
        return;
    };
    let page = ServiceWebPage::CiRun {
        branch: upstream.branch.clone(),
    };
    let Some(client) = Hosts::of_project(&entry.project_id, cx) else {
        return open_found_page(Err(ClientError::Disconnected), integration, cx);
    };
    let finding = client.find_web_page(worktree.clone(), page);
    cx.spawn(async move |cx| {
        let found = finding.await;
        cx.update(|cx| open_found_page(found, integration, cx));
    })
    .detach();
}

fn open_found_page(
    found: Result<Result<String, ServiceReadFailure>, ClientError>,
    integration: ServiceIntegration,
    cx: &mut App,
) {
    match found {
        Ok(Ok(page)) => open_page(&page, integration, cx),
        Ok(Err(failure)) => say_not_opened(&failure_text(&failure, integration), integration, cx),
        Err(error) => say_not_opened(&error.to_string(), integration, cx),
    }
}

/// `page` came from a service or its tool, so only a web address is followed.
fn open_page(page: &str, integration: ServiceIntegration, cx: &mut App) {
    let is_web_address = page.starts_with("https://") || page.starts_with("http://");
    if !is_web_address || !open_url(page, cx) {
        let message = t!("error-link-not-opened-message", link = page);
        say_not_opened(&message, integration, cx);
    }
}

fn say_not_opened(reason: &str, integration: ServiceIntegration, cx: &mut App) {
    let title = t!(
        "error-service-not-opened",
        service = service_name(integration)
    );
    alert_in_main_window(&title, reason, cx);
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use gpui::TestAppContext;
    use multishell_daemon::{BranchServices, ProjectServices, ServiceReading};

    use super::super::hear;
    use super::super::samples::pull_request;
    use super::*;
    use crate::alert_words::AlertWords;
    use crate::platform::{REFUSED_HOST_FOR_TEST, opened_urls_for_test};
    use crate::workspace::alerts_before_window_for_test;

    const PROJECT: &str = "/code/widgets";

    fn worktree(branch: &str) -> Worktree {
        let mut worktree = Worktree::new(
            Path::new("/code/widgets-feat"),
            PathBuf::from(PROJECT),
            "abc".to_owned(),
        );
        worktree.branch = Some(branch.to_owned());
        worktree
    }

    fn is_offered(branch: &str, state: PullRequestState, reading: ServiceReading) -> bool {
        let cx = TestAppContext::single();
        cx.update(|cx| {
            let services = BranchServices {
                pull_request: Some(pull_request(7, state)),
                ..BranchServices::default()
            };
            let heard = ProjectServices {
                pull_requests: Some(reading),
                branches: [(branch.to_owned(), services)].into(),
                ..ProjectServices::default()
            };
            hear(PathBuf::from(PROJECT), heard, cx);
            openable_pull_request(&worktree(branch), cx).is_some()
        })
    }

    #[test]
    fn a_pull_request_opens_once_its_host_has_answered_unless_closed_or_the_trunks() {
        let read = ServiceReading {
            integration: ServiceIntegration::GitHub,
            has_answered: true,
            standing: ServiceStanding::Read,
        };
        let unread = ServiceReading {
            has_answered: false,
            ..read
        };
        let not_hosted = ServiceReading {
            standing: ServiceStanding::NotHosted,
            ..read
        };
        use PullRequestState::{Closed, Draft, Merged};

        assert!(is_offered("feat", Draft, read));
        assert!(is_offered("feat", Merged, read));
        assert!(!is_offered("feat", Closed, read));
        assert!(!is_offered("feat", Draft, unread));
        assert!(!is_offered("feat", Draft, not_hosted));
        assert!(!is_offered("main", Draft, read));
    }

    #[test]
    fn a_found_page_opens_on_the_desktop_only_where_it_is_a_web_address() {
        let cx = TestAppContext::single();
        let refused = format!("https://{REFUSED_HOST_FOR_TEST}/runs/1");
        let alerts = cx.update(|cx| {
            for page in [
                "https://app.circleci.com/runs/1",
                "file:///etc/passwd",
                &refused,
            ] {
                open_found_page(Ok(Ok(page.to_owned())), ServiceIntegration::CircleCi, cx);
            }
            open_found_page(
                Ok(Err(ServiceReadFailure::LoggedOut)),
                ServiceIntegration::CircleCi,
                cx,
            );
            assert_eq!(
                opened_urls_for_test(cx),
                ["https://app.circleci.com/runs/1", refused.as_str()]
            );
            alerts_before_window_for_test(cx)
        });

        let refusals = [
            "No application opened file:///etc/passwd.".to_owned(),
            format!("No application opened {refused}."),
            "CircleCI is not logged in".to_owned(),
        ];
        assert_eq!(
            alerts,
            refusals.map(|message| AlertWords {
                title: "CircleCI did not open the page".to_owned(),
                message,
            })
        );
    }
}
