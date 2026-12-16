//! What each host's daemon found for the pages that name its tools: the shells
//! a tab may start, and what `gh` and `circleci` say of themselves.

use std::collections::HashMap;

use gpui::{App, Global};
use multishell_core::model::project::HostName;
use multishell_core::model::settings::ServiceIntegration;
use multishell_daemon::{HostShells, ServiceToolStatus};

use super::location::{SettingsLocation, SettingsScope, SettingsSection};
use crate::agent_launch::find_agents;
use crate::app::log_error;
use crate::editor_detection::find_editors;
use crate::hosts::Hosts;
use crate::words::t;
use crate::workspace_state::saved_workspace;

/// By host, `None` for this machine; a host not heard from is absent.
#[derive(Default)]
struct KnownHostTools {
    shells: HashMap<Option<HostName>, HostShells>,
    services: HashMap<Option<HostName>, Vec<(ServiceIntegration, ServiceToolStatus)>>,
}

impl Global for KnownHostTools {}

/// Asks as the page opens, so a tool installed since the last look is seen.
pub(super) fn page_opened(location: &SettingsLocation, cx: &mut App) {
    let host = host_of(&location.scope, cx);
    match location.section {
        SettingsSection::Terminal => find_shells(host, cx),
        SettingsSection::Integrations => read_service_tools(host, cx),
        _ => {}
    }
}

pub(super) fn host_connected(host: &str, shown: &SettingsLocation, cx: &mut App) {
    if host_of(&shown.scope, cx).as_deref() == Some(host) {
        page_opened(shown, cx);
    }
}

pub(super) fn service_tools_changed(shown: &SettingsLocation, cx: &mut App) {
    if shown.section == SettingsSection::Integrations {
        page_opened(shown, cx);
    }
}

fn host_of(scope: &SettingsScope, cx: &App) -> Option<HostName> {
    let SettingsScope::Project(id) = scope else {
        return None;
    };
    saved_workspace(cx)?.project(id)?.host.clone()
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

pub(super) fn hear_shells(host: Option<HostName>, shells: HostShells, cx: &mut App) {
    let known = cx.default_global::<KnownHostTools>();
    known.shells.insert(host, shells);
    cx.refresh_windows();
}

pub(super) fn known_shells<'a>(host: Option<&str>, cx: &'a App) -> Option<&'a HostShells> {
    let known = cx.try_global::<KnownHostTools>()?;
    known.shells.get(&host.map(str::to_owned))
}

/// The last answer goes first, as a login may have changed since it.
fn read_service_tools(host: Option<HostName>, cx: &mut App) {
    if cx.has_global::<KnownHostTools>() {
        let known = cx.global_mut::<KnownHostTools>();
        known.services.remove(&host);
    }
    let Some(client) = Hosts::client(host.as_deref(), cx) else {
        return;
    };
    let reading = client.read_service_tools();
    cx.spawn(async move |cx| match reading.await {
        Ok(tools) => cx.update(|cx| {
            let known = cx.default_global::<KnownHostTools>();
            known.services.insert(host, tools);
            cx.refresh_windows();
        }),
        Err(error) => log_error("asking a host's gh and circleci", &error),
    })
    .detach();
}

pub(super) fn known_service_tool<'a>(
    host: Option<&str>,
    integration: ServiceIntegration,
    cx: &'a App,
) -> Option<&'a ServiceToolStatus> {
    let known = cx.try_global::<KnownHostTools>()?;
    let tools = known.services.get(&host.map(str::to_owned))?;
    tools
        .iter()
        .find(|(asked, _)| *asked == integration)
        .map(|(_, status)| status)
}

/// The line under an integration's switch, naming the command that would fix
/// what is wrong. `None` while its tool is still being asked. Homebrew is only
/// named for this Mac, another host having its own package manager.
pub(super) fn service_tool_caption(
    integration: ServiceIntegration,
    status: Option<&ServiceToolStatus>,
    is_on_this_mac: bool,
) -> String {
    let tool = integration.executable_name();
    let homebrew = if is_on_this_mac { "yes" } else { "no" };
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
        Some(ServiceToolStatus::NeedsGit) => t!("integrations-needs-git", tool = tool),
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
    use super::*;

    #[test]
    fn a_tool_not_yet_heard_from_is_being_asked_and_each_fault_names_its_command() {
        let caption = |status| service_tool_caption(ServiceIntegration::GitHub, status, true);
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
    fn homebrew_is_not_named_for_a_tool_another_host_lacks() {
        let missing = Some(&ServiceToolStatus::NotInstalled);
        let caption = service_tool_caption(ServiceIntegration::GitHub, missing, false);
        assert!(caption.contains("gh is not on"));
        assert!(!caption.contains("brew"));
    }

    #[test]
    fn a_tool_logged_in_names_its_version_and_the_account_where_it_gave_one() {
        let ready = |account: Option<&str>| {
            let status = ServiceToolStatus::Ready {
                version: "2.103.2".to_owned(),
                account: account.map(str::to_owned),
            };
            service_tool_caption(ServiceIntegration::GitHub, Some(&status), true)
        };
        assert_eq!(ready(Some("octocat")), "gh 2.103.2, logged in as octocat.");
        assert_eq!(ready(None), "gh 2.103.2, logged in.");
    }
}
