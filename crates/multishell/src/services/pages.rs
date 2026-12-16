//! Opening a worktree's pull request or CI run on its service's site, always on
//! this desktop. See Docs/design/services/marks-and-pages.md.

use std::path::Path;

#[cfg(test)]
use gpui::Global;
use gpui::{App, AsyncApp};
use multishell_core::model::settings::ServiceIntegration;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_daemon::{
    Client, ClientError, PullRequestState, ServiceReadFailure, ServiceStanding, ServiceWebPage,
};

use super::new_pull_request::is_creating;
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

type FoundPage = Result<Result<String, ServiceReadFailure>, ClientError>;

/// What can be done about a worktree's pull request on its host's site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PullRequestOffer {
    Open { number: u64 },
    Create { is_under_way: bool },
}

/// `None` until the host has answered, as the branch may have one, and for the
/// trunk. One closed or outgrown is no bar: the host takes a new one from the branch.
pub(crate) fn pull_request_offer(worktree: &Worktree, cx: &App) -> Option<PullRequestOffer> {
    let reading = heard_of_project(&worktree.project_id, cx)?.pull_requests?;
    if !reading.has_answered
        || reading.standing == ServiceStanding::NotHosted
        || !can_head_pull_request(worktree, &trunk_or_usual(&worktree.project_id, cx))
    {
        return None;
    }
    let shown = of_worktree(worktree, cx)
        .filter(|it| !it.is_pull_request_outgrown)
        .and_then(|it| it.pull_request.as_ref());
    Some(match shown {
        Some(shown) if shown.state != PullRequestState::Closed => PullRequestOffer::Open {
            number: shown.number,
        },
        _ => PullRequestOffer::Create {
            is_under_way: is_creating(worktree.id(), cx),
        },
    })
}

/// Never the trunk, a detached head or a bare repository.
pub(super) fn can_head_pull_request(worktree: &Worktree, trunk: &str) -> bool {
    !worktree.is_bare
        && worktree
            .branch
            .as_deref()
            .is_some_and(|branch| branch != trunk)
}

/// What a new pull request merges into.
pub(super) fn trunk_or_usual(project: &Path, cx: &App) -> String {
    trunk_of(project, cx).unwrap_or(USUAL_TRUNK).to_owned()
}

/// Nothing while a stand-in answers: what it names is on no site.
pub(crate) fn open_pull_request(worktree: &WorktreeId, cx: &mut App) {
    if Hosts::are_services_stood_in_for(cx) {
        return;
    }
    let shown = saved_workspace(cx)
        .and_then(|workspace| workspace.worktree(worktree))
        .and_then(|worktree| of_worktree(worktree, cx)?.pull_request.as_ref());
    if let Some(page) = shown.map(|it| it.url.clone()) {
        open_page(&page, ServiceIntegration::GitHub, cx);
    }
}

/// The branch's newest run, whose address the host's own tool is asked for.
pub(crate) fn open_ci_run(worktree: &WorktreeId, cx: &mut App) {
    let Some(entry) = saved_workspace(cx).and_then(|workspace| workspace.worktree(worktree)) else {
        return;
    };
    let Some(upstream) = of_worktree(entry, cx).and_then(|it| it.upstream.as_ref()) else {
        return;
    };
    let page = ServiceWebPage::CiRun {
        branch: upstream.branch.clone(),
    };
    open_ci_page(entry.clone(), page, cx);
}

/// `job` is its service's own id for it.
pub(crate) fn open_ci_job(worktree: &WorktreeId, job: String, cx: &mut App) {
    let entry = saved_workspace(cx).and_then(|workspace| workspace.worktree(worktree));
    if let Some(entry) = entry.cloned() {
        open_ci_page(entry, ServiceWebPage::CiJob { id: job }, cx);
    }
}

fn open_ci_page(worktree: Worktree, page: ServiceWebPage, cx: &mut App) {
    let client = Hosts::of_project(&worktree.project_id, cx);
    cx.spawn(async move |cx| {
        let integration = ServiceIntegration::CircleCi;
        find_and_open(client, worktree.id(), page, integration, cx).await;
    })
    .detach();
}

/// Nothing while a stand-in answers, as `open_pull_request`.
pub(super) async fn find_and_open(
    client: Option<Client>,
    worktree: &Path,
    page: ServiceWebPage,
    integration: ServiceIntegration,
    cx: &mut AsyncApp,
) {
    if cx.update(|cx| Hosts::are_services_stood_in_for(cx)) {
        return;
    }
    let found = match client {
        Some(client) => find_page(&client, worktree, page, cx).await,
        None => Err(ClientError::Disconnected),
    };
    cx.update(|cx| open_found_page(found, integration, cx));
}

#[cfg(not(test))]
async fn find_page(
    client: &Client,
    worktree: &Path,
    page: ServiceWebPage,
    _: &mut AsyncApp,
) -> FoundPage {
    client.find_web_page(worktree.to_path_buf(), page).await
}

/// The daemon would run the account's own `gh` or `circleci`, so a test only
/// records what was asked for.
#[cfg(test)]
async fn find_page(
    _: &Client,
    worktree: &Path,
    page: ServiceWebPage,
    cx: &mut AsyncApp,
) -> FoundPage {
    let asked = (worktree.to_path_buf(), page);
    cx.update(|cx| cx.default_global::<AskedPages>().0.push(asked));
    Ok(Ok(PAGE_FOUND_FOR_TEST.to_owned()))
}

#[cfg(test)]
pub(super) const PAGE_FOUND_FOR_TEST: &str = "https://example.com/page";

#[cfg(test)]
#[derive(Default)]
struct AskedPages(Vec<(std::path::PathBuf, ServiceWebPage)>);

#[cfg(test)]
impl Global for AskedPages {}

#[cfg(test)]
pub(crate) fn asked_pages_for_test(cx: &App) -> Vec<(std::path::PathBuf, ServiceWebPage)> {
    cx.try_global::<AskedPages>()
        .map(|asked| asked.0.clone())
        .unwrap_or_default()
}

fn open_found_page(found: FoundPage, integration: ServiceIntegration, cx: &mut App) {
    match found {
        Ok(Ok(page)) => open_page(&page, integration, cx),
        Ok(Err(failure)) => say_not_opened(&failure_text(&failure, integration), integration, cx),
        Err(error) => say_not_opened(&error.to_string(), integration, cx),
    }
}

/// What a check's poster wrote can be any link at all.
pub(crate) fn is_web_address(page: &str) -> bool {
    page.starts_with("https://") || page.starts_with("http://")
}

/// `page` came from a service or its tool, so only a web address is followed.
pub(crate) fn open_page(page: &str, integration: ServiceIntegration, cx: &mut App) {
    if !is_web_address(page) || !open_url(page, cx) {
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

    fn offer(
        branch: &str,
        state: Option<PullRequestState>,
        reading: ServiceReading,
    ) -> Option<PullRequestOffer> {
        let cx = TestAppContext::single();
        cx.update(|cx| {
            let services = BranchServices {
                pull_request: state.map(|it| pull_request(7, it)),
                ..BranchServices::default()
            };
            let heard = ProjectServices {
                pull_requests: Some(reading),
                branches: [(branch.to_owned(), services)].into(),
                ..ProjectServices::default()
            };
            hear(PathBuf::from(PROJECT), heard, cx);
            pull_request_offer(&worktree(branch), cx)
        })
    }

    #[test]
    fn once_the_host_answers_a_branch_opens_its_pull_request_or_creates_one_past_a_closed_one() {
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

        let opens = Some(PullRequestOffer::Open { number: 7 });
        let creates = Some(PullRequestOffer::Create {
            is_under_way: false,
        });
        assert_eq!(offer("feat", Some(Draft), read), opens);
        assert_eq!(offer("feat", Some(Merged), read), opens);
        assert_eq!(offer("feat", Some(Closed), read), creates);
        assert_eq!(offer("feat", None, read), creates);
        for state in [Some(Draft), None] {
            assert_eq!(offer("feat", state, unread), None);
            assert_eq!(offer("feat", state, not_hosted), None);
            assert_eq!(offer("main", state, read), None);
        }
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
