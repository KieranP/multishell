//! What the pages that name tools found: the shells a tab of each host may
//! start, and what this machine's `gh` and `circleci` say of themselves.

use std::collections::{HashMap, HashSet};

use gpui::{App, Global, Task};
use multishell_core::model::project::HostName;
use multishell_core::model::settings::ServiceIntegration;
use multishell_daemon::HostShells;
use multishell_services::ServiceToolStatus;

use super::location::{SettingsLocation, SettingsScope, SettingsSection};
use crate::agent_launch::find_agents;
use crate::app::log_error;
use crate::editor_detection::find_editors;
use crate::hosts::Hosts;
use crate::services;
use crate::words::t;
use crate::workspace_state::listed_project;
use crate::worktrees::is_git_missing;

type ServiceTools = Vec<(ServiceIntegration, ServiceToolStatus)>;

#[derive(Default)]
struct KnownHostTools {
    /// By host, `None` for this machine; a host not heard from is absent.
    shells: HashMap<Option<HostName>, HostShells>,
    /// `None` while they are asked.
    services: Option<ServiceTools>,
    /// The last asking of them; dropping it drops the answer.
    asking_services: Option<Task<()>>,
    /// `None` for this machine.
    hosts_without_git: HashSet<Option<HostName>>,
}

impl Global for KnownHostTools {}

/// Asks as the page opens, so a tool installed since the last look is seen.
pub(super) fn page_opened(location: &SettingsLocation, cx: &mut App) {
    match location.section {
        SettingsSection::Terminal => find_shells(host_of(&location.scope, cx), cx),
        SettingsSection::Integrations => {
            read_service_tools(cx);
            look_for_git(host_of(&location.scope, cx), cx);
        }
        SettingsSection::Worktrees => look_for_git(host_of(&location.scope, cx), cx),
        _ => {}
    }
}

pub(super) fn host_connected(host: &str, shown: &SettingsLocation, cx: &mut App) {
    if host_of(&shown.scope, cx).as_deref() != Some(host) {
        return;
    }
    let host = Some(host.to_owned());
    match shown.section {
        SettingsSection::Terminal => find_shells(host, cx),
        SettingsSection::Integrations | SettingsSection::Worktrees => look_for_git(host, cx),
        _ => {}
    }
}

pub(super) fn service_tools_changed(shown: &SettingsLocation, cx: &mut App) {
    if shown.section == SettingsSection::Integrations {
        read_service_tools(cx);
        look_for_git(host_of(&shown.scope, cx), cx);
    }
}

fn host_of(scope: &SettingsScope, cx: &App) -> Option<HostName> {
    let SettingsScope::Project(id) = scope else {
        return None;
    };
    listed_project(id, cx)?.host.clone()
}

/// A Refresh: the login shell is asked again, then everything looked for on
/// the PATH it gives. Looked for on the last one where it cannot be asked.
pub(super) fn refresh_tools(host: Option<HostName>, cx: &mut App) {
    let Some(client) = Hosts::client(host.as_deref(), cx) else {
        return;
    };
    let asking = client.ask_login_shell_again();
    cx.spawn(async move |cx| {
        if let Err(error) = asking.await {
            log_error("asking a host's login shell again", &error);
        }
        cx.update(|cx| {
            find_agents(host.as_deref(), &client, cx);
            if host.is_none() {
                find_editors(&client, cx);
                if let Some(services) = services::connection(cx) {
                    services.look_for_tools_again();
                }
            }
            find_shells(host, cx);
        });
    })
    .detach();
}

fn find_shells(host: Option<HostName>, cx: &mut App) {
    let Some(client) = Hosts::client(host.as_deref(), cx) else {
        return;
    };
    let finding = client.find_shells();
    cx.spawn(async move |cx| match finding.await {
        Ok(shells) => cx.update(|cx| hear_shells(host, shells, cx)),
        Err(error) => log_error("finding the shells a host has", &error),
    })
    .detach();
}

fn hear_shells(host: Option<HostName>, shells: HostShells, cx: &mut App) {
    let known = cx.default_global::<KnownHostTools>();
    known.shells.insert(host, shells);
    cx.refresh_windows();
}

pub(super) fn known_shells<'a>(host: Option<&str>, cx: &'a App) -> Option<&'a HostShells> {
    let known = cx.try_global::<KnownHostTools>()?;
    known.shells.get(&host.map(str::to_owned))
}

/// The last answer goes first, as a login may have changed since it.
fn read_service_tools(cx: &mut App) {
    cx.default_global::<KnownHostTools>().services = None;
    let Some(services) = services::connection(cx) else {
        return;
    };
    hear_service_tools(services.tool_statuses(), cx);
}

fn hear_service_tools(asking: impl Future<Output = ServiceTools> + 'static, cx: &mut App) {
    let asking = cx.spawn(async move |cx| {
        let answer = asking.await;
        cx.update(|cx| {
            cx.default_global::<KnownHostTools>().services = Some(answer);
            cx.refresh_windows();
        });
    });
    cx.default_global::<KnownHostTools>().asking_services = Some(asking);
}

/// The project's host's, as only its git can say which repository to ask about.
fn look_for_git(host: Option<HostName>, cx: &mut App) {
    let Some(client) = Hosts::client(host.as_deref(), cx) else {
        return;
    };
    cx.spawn(async move |cx| {
        if let Some(is_missing) = is_git_missing(&client).await {
            cx.update(|cx| hear_whether_git_is_missing(host, is_missing, cx));
        }
    })
    .detach();
}

pub(super) fn hear_whether_git_is_missing(host: Option<HostName>, is_missing: bool, cx: &mut App) {
    let known = cx.default_global::<KnownHostTools>();
    let has_changed = if is_missing {
        known.hosts_without_git.insert(host)
    } else {
        known.hosts_without_git.remove(&host)
    };
    if has_changed {
        cx.refresh_windows();
    }
}

/// `true` until its host says otherwise.
pub(super) fn has_git(host: Option<&str>, cx: &App) -> bool {
    cx.try_global::<KnownHostTools>()
        .is_none_or(|known| !known.hosts_without_git.contains(&host.map(str::to_owned)))
}

/// `None` while it is being asked.
pub(super) fn known_service_tool(
    integration: ServiceIntegration,
    cx: &App,
) -> Option<&ServiceToolStatus> {
    let known = cx.try_global::<KnownHostTools>()?.services.as_ref()?;
    let (_, status) = known.iter().find(|(asked, _)| *asked == integration)?;
    Some(status)
}

/// The line under an integration's switch, naming the command that would fix what is wrong.
pub(super) fn service_tool_caption(
    integration: ServiceIntegration,
    status: Option<&ServiceToolStatus>,
    has_git: bool,
    has_homebrew: bool,
) -> String {
    let tool = integration.executable_name();
    let homebrew = if has_homebrew { "yes" } else { "no" };
    let said = |words: String| t!("integrations-unreadable", tool = tool, said = words);
    match status {
        None => t!("integrations-checking", tool = tool),
        Some(ServiceToolStatus::NotInstalled) => {
            t!(
                "integrations-not-installed",
                tool = tool,
                homebrew = homebrew
            )
        }
        Some(_) if !has_git => t!("integrations-needs-git", tool = tool),
        Some(ServiceToolStatus::LoggedOut) => t!("integrations-logged-out", tool = tool),
        Some(ServiceToolStatus::Ready {
            version,
            account: Some(account),
        }) => t!(
            "integrations-ready-as",
            tool = tool,
            version = version.as_str(),
            account = account.as_str()
        ),
        Some(ServiceToolStatus::Ready {
            version,
            account: None,
        }) => t!(
            "integrations-ready",
            tool = tool,
            version = version.as_str()
        ),
        Some(ServiceToolStatus::TooOld { version, minimum }) => t!(
            "integrations-too-old",
            tool = tool,
            version = version.as_str(),
            minimum = minimum.as_str(),
            homebrew = homebrew
        ),
        Some(ServiceToolStatus::SaidNoVersion) => said(t!("integrations-no-version")),
        Some(ServiceToolStatus::SaidNothingOfALogin) => said(t!("integrations-no-login")),
        Some(ServiceToolStatus::Unreadable { said: words }) => said(words.clone()),
    }
}

#[cfg(test)]
mod tests {
    use multishell_core::model::project::ProjectId;
    use multishell_test_support::wait::poll_until;

    use super::*;
    use crate::test_support::scratch_project::{HOST, cut_link, scratch_on_a_host};

    #[test]
    fn a_tool_not_yet_heard_from_is_being_asked_and_each_fault_names_its_command() {
        let caption = |status: Option<&ServiceToolStatus>| {
            service_tool_caption(ServiceIntegration::GitHub, status, true, true)
        };
        assert_eq!(caption(None), "Asking gh…");
        assert!(caption(Some(&ServiceToolStatus::LoggedOut)).contains("gh auth login"));
        assert!(caption(Some(&ServiceToolStatus::NotInstalled)).contains("brew install gh"));
        let too_old = ServiceToolStatus::TooOld {
            version: "2.1".to_owned(),
            minimum: "2.40".to_owned(),
        };
        assert!(caption(Some(&too_old)).contains("2.40 or later"));
        assert!(caption(Some(&too_old)).contains("brew upgrade gh"));
    }

    #[test]
    fn the_answer_is_this_machines_and_is_asked_again_as_the_page_opens() {
        let cx = gpui::TestAppContext::single();
        cx.executor().allow_parking();
        let opened = SettingsLocation {
            scope: SettingsScope::Project(ProjectId::new("/srv/app")),
            section: SettingsSection::Integrations,
        };
        let known = |cx: &App| known_service_tool(ServiceIntegration::GitHub, cx).cloned();
        cx.update(|cx| {
            Hosts::start_for_test(cx);
            page_opened(&opened, cx);
            assert_eq!(known(cx), None);
        });
        let has_answered = poll_until(std::time::Duration::from_secs(20), || {
            cx.run_until_parked();
            cx.read(known).is_some()
        });

        assert!(has_answered);
        assert_eq!(cx.read(known), Some(ServiceToolStatus::NotInstalled));
        cx.update(|cx| {
            page_opened(&opened, cx);
            assert_eq!(known(cx), None);
        });
    }

    #[test]
    fn an_older_answer_of_the_tools_never_lands_over_a_newer_one() {
        let cx = gpui::TestAppContext::single();
        let (older, older_heard) = tokio::sync::oneshot::channel();
        let (newer, newer_heard) = tokio::sync::oneshot::channel();
        let statuses = |status| vec![(ServiceIntegration::GitHub, status)];
        cx.update(|cx| {
            for heard in [older_heard, newer_heard] {
                hear_service_tools(async move { heard.await.unwrap() }, cx);
            }
        });

        newer.send(statuses(ServiceToolStatus::LoggedOut)).unwrap();
        cx.run_until_parked();
        let _dropped = older.send(statuses(ServiceToolStatus::NotInstalled));
        cx.run_until_parked();

        let known = cx.read(|cx| known_service_tool(ServiceIntegration::GitHub, cx).cloned());
        assert_eq!(known, Some(ServiceToolStatus::LoggedOut));
    }

    #[test]
    fn homebrew_is_not_named_where_there_is_none() {
        let missing = Some(&ServiceToolStatus::NotInstalled);
        let caption = service_tool_caption(ServiceIntegration::GitHub, missing, true, false);
        assert_eq!(caption, "gh is not on your login shell's PATH.");
    }

    #[test]
    fn an_installed_tool_reads_nothing_without_git_and_a_missing_one_is_missing_first() {
        let without_git =
            |status| service_tool_caption(ServiceIntegration::GitHub, Some(&status), false, true);
        let needs_git = "gh is installed, but nothing is read without git.";
        assert_eq!(without_git(ServiceToolStatus::LoggedOut), needs_git);
        let missing = without_git(ServiceToolStatus::NotInstalled);
        assert!(missing.contains("brew install gh"), "{missing}");
    }

    #[test]
    fn git_is_taken_to_be_there_until_its_host_says_it_is_missing_and_again_once_it_is_found() {
        gpui::TestAppContext::single().update(|cx| {
            assert!(has_git(Some("box"), cx));

            hear_whether_git_is_missing(Some("box".to_owned()), true, cx);
            assert!(!has_git(Some("box"), cx));
            assert!(has_git(None, cx));

            hear_whether_git_is_missing(Some("box".to_owned()), false, cx);
            assert!(has_git(Some("box"), cx));
        });
    }

    #[test]
    fn a_page_that_says_whether_git_is_there_asks_again_as_its_host_connects() {
        for section in [SettingsSection::Integrations, SettingsSection::Worktrees] {
            let (mut scratch, _daemon) = scratch_on_a_host();
            let shown = SettingsLocation {
                scope: SettingsScope::Project(ProjectId::new(&scratch.repository)),
                section,
            };
            scratch.cx.update(|cx| {
                hear_whether_git_is_missing(Some(HOST.to_owned()), true, cx);
                host_connected(HOST, &shown, cx);
            });

            scratch.until(|cx| cx.read(|cx| has_git(Some(HOST), cx)));
        }
    }

    #[test]
    fn a_host_that_drops_as_it_is_asked_for_git_is_still_known_to_have_none() {
        let (scratch, daemon) = scratch_on_a_host();
        let opened = SettingsLocation {
            scope: SettingsScope::Project(ProjectId::new(&scratch.repository)),
            section: SettingsSection::Worktrees,
        };
        scratch.cx.update(|cx| {
            hear_whether_git_is_missing(Some(HOST.to_owned()), true, cx);
            page_opened(&opened, cx);
            cut_link(&daemon, cx);
        });
        scratch.cx.run_until_parked();

        assert!(!scratch.cx.read(|cx| has_git(Some(HOST), cx)));
    }

    #[test]
    fn a_tool_logged_in_names_its_version_and_the_account_where_it_gave_one() {
        let ready = |account: Option<&str>| {
            let status = ServiceToolStatus::Ready {
                version: "2.103.2".to_owned(),
                account: account.map(str::to_owned),
            };
            service_tool_caption(ServiceIntegration::GitHub, Some(&status), true, true)
        };
        assert_eq!(ready(Some("octocat")), "gh 2.103.2, logged in as octocat.");
        assert_eq!(ready(None), "gh 2.103.2, logged in.");
    }
}
