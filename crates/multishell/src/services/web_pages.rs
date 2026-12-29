//! Opening a worktree's pull request or CI run on its service's site, always on
//! this desktop. See docs/design/services/marks-and-pages.md.

#[cfg(test)]
use gpui::Global;
use gpui::{App, AsyncApp};
use multishell_core::model::project::ProjectId;
use multishell_core::model::settings::ServiceIntegration;
use multishell_core::model::worktree::{Worktree, WorktreeId, WorktreeRowId};
use multishell_git::USUAL_DEFAULT_BRANCH;
use multishell_platform::open_url;
use multishell_services::{PullRequestState, ServiceReadFailure, ServiceStanding, ServiceWebPage};

use super::new_pull_request::is_creating;
use super::wording::failure_text;
use super::{heard_of_project, heard_pull_request, of_worktree, service_name};
use crate::dialogs::alert_words::AlertWords;
use crate::dialogs::alerts::alert_in_main_window;
use crate::git_state::trunk_of;
use crate::services::is_stood_in_for;
use crate::words::t;
use crate::workspace_state::{listed_worktree, worktree_in_row};

type FoundPage = Result<String, ServiceReadFailure>;

/// What can be done about a worktree's pull request on its host's site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PullRequestOffer {
    Open { number: u64 },
    Create { is_under_way: bool },
}

/// `None` until the host has answered, as the branch may have one, and for the
/// trunk. One closed or outgrown is no bar: the host takes a new one from the branch.
pub(crate) fn pull_request_offer(worktree: &Worktree, cx: &App) -> Option<PullRequestOffer> {
    let host = heard_of_project(&worktree.project_id, cx)?.pull_request_host?;
    if !host.has_answered
        || host.standing == ServiceStanding::NotHosted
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

/// What a new pull request merges into, the usual name standing in for a trunk
/// not yet or never found.
pub(crate) fn trunk_or_usual(project: &ProjectId, cx: &App) -> String {
    trunk_of(project, cx)
        .unwrap_or(USUAL_DEFAULT_BRANCH)
        .to_owned()
}

/// Nothing while a stand-in answers: what it names is on no site.
pub(crate) fn open_pull_request(row: &WorktreeRowId, cx: &mut App) {
    if is_stood_in_for(cx) {
        return;
    }
    let heard = worktree_in_row(row, cx).and_then(|entry| heard_pull_request(entry, cx));
    if let Some(pull_request_url) = heard.map(|it| it.url.clone()) {
        open_page(&pull_request_url, ServiceIntegration::GitHub, cx);
    }
}

/// The branch's newest run, whose address `circleci` is asked for.
pub(crate) fn open_ci_run(row: &WorktreeRowId, cx: &mut App) {
    let Some(entry) = worktree_in_row(row, cx) else {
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
    if let Some(entry) = listed_worktree(worktree, cx).cloned() {
        open_ci_page(entry, ServiceWebPage::CiJob { id: job }, cx);
    }
}

fn open_ci_page(worktree: Worktree, page: ServiceWebPage, cx: &mut App) {
    cx.spawn(async move |cx| {
        find_and_open(&worktree, page, ServiceIntegration::CircleCi, cx).await;
    })
    .detach();
}

/// Nothing while a stand-in answers, as `open_pull_request`.
pub(super) async fn find_and_open(
    worktree: &Worktree,
    page: ServiceWebPage,
    integration: ServiceIntegration,
    cx: &mut AsyncApp,
) {
    if cx.update(|cx| is_stood_in_for(cx)) {
        return;
    }
    let found = find_page(worktree, page, cx).await;
    cx.update(|cx| open_found_page(found, integration, cx));
}

#[cfg(not(test))]
async fn find_page(worktree: &Worktree, page: ServiceWebPage, cx: &mut AsyncApp) -> FoundPage {
    let asked = cx.update(|cx| {
        let place = crate::hosts::place_of_worktree(worktree.id(), cx)?;
        Some((super::connection(cx)?, place))
    });
    let (services, place) = asked.ok_or(ServiceReadFailure::NotRun)?;
    let project = worktree.project_id.clone();
    services
        .find_web_page(project.to_path_buf(), place, page)
        .await
}

/// The account's own `gh` or `circleci` would run, so a test only records what was
/// asked for.
#[cfg(test)]
async fn find_page(worktree: &Worktree, page: ServiceWebPage, cx: &mut AsyncApp) -> FoundPage {
    let asked = (worktree.folder().to_path_buf(), page);
    cx.update(|cx| cx.default_global::<AskedPages>().0.push(asked));
    Ok(PAGE_FOUND_FOR_TEST.to_owned())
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
        Ok(page) => open_page(&page, integration, cx),
        Err(failure) => say_not_opened(&failure_text(&failure, integration), integration, cx),
    }
}

/// What a check's poster wrote can be any link at all.
pub(crate) fn is_web_address(page: &str) -> bool {
    page.split_once("://").is_some_and(|(scheme, _)| {
        scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http")
    })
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
    alert_in_main_window(&AlertWords::new(title, reason.to_owned()), cx);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use gpui::TestAppContext;
    use multishell_platform::{REFUSED_HOST_FOR_TEST, opened_urls_for_test};
    use multishell_services::{BranchServices, ProjectServices, ServiceState};

    use super::super::hear;
    use super::super::samples::pull_request;
    use super::*;
    use crate::dialogs::alerts::alerts_before_window_for_test;

    const PROJECT: &str = "/code/widgets";

    fn worktree(branch: &str) -> Worktree {
        let mut worktree = Worktree::new(
            Path::new("/code/widgets-feat"),
            ProjectId::new(PROJECT),
            "abc".to_owned(),
        );
        worktree.branch = Some(branch.to_owned());
        worktree
    }

    fn offer(
        branch: &str,
        state: Option<PullRequestState>,
        host: ServiceState,
    ) -> Option<PullRequestOffer> {
        let cx = TestAppContext::single();
        cx.update(|cx| {
            let services = BranchServices {
                pull_request: state.map(|it| pull_request(7, it)),
                ..BranchServices::default()
            };
            let heard = ProjectServices {
                pull_request_host: Some(host),
                branches: [(branch.to_owned(), services)].into(),
                ..ProjectServices::default()
            };
            hear(ProjectId::new(PROJECT), heard, cx);
            pull_request_offer(&worktree(branch), cx)
        })
    }

    #[test]
    fn once_the_host_answers_a_branch_opens_its_pull_request_or_creates_one_past_a_closed_one() {
        let read = ServiceState {
            has_answered: true,
            standing: ServiceStanding::Read,
        };
        let unread = ServiceState {
            has_answered: false,
            ..read
        };
        let not_hosted = ServiceState {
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
    fn only_an_http_or_https_address_is_a_web_address_however_its_scheme_is_cased() {
        for page in [
            "https://a.com",
            "http://a.com",
            "HTTPS://a.com",
            "Http://a.com",
        ] {
            assert!(is_web_address(page), "{page}");
        }
        for page in [
            "",
            "https",
            "https:a.com",
            "https:/a.com",
            " https://a.com",
            "httpsx://a.com",
            "file:///etc/passwd",
            "FILE:///etc/passwd",
            "ssh://a.com",
            "javascript:open('https://a.com')",
            "vscode://https://a.com",
        ] {
            assert!(!is_web_address(page), "{page}");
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
                open_found_page(Ok(page.to_owned()), ServiceIntegration::CircleCi, cx);
            }
            open_found_page(
                Err(ServiceReadFailure::LoggedOut),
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
