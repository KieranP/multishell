//! Which agents each host can start, as its daemon found them on its login shell's PATH: asked
//! once a connection, kept for the run. A failed scan is run again as a list of its agents opens.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use gpui::{App, Global};
use multishell_core::model::project::HostName;
use multishell_daemon::{Client, HostAgents};

use crate::app::log_error;
use crate::hosts::Hosts;

/// By host, `None` for this machine.
#[derive(Default)]
struct KnownHostAgents {
    found: HashMap<Option<HostName>, HostAgents>,
    unanswered: HashSet<Option<HostName>>,
}

impl Global for KnownHostAgents {}

/// The answer lands when the host's login shell has given it.
pub(crate) fn find_agents(host: Option<&str>, client: &Client, cx: &mut App) {
    let host = host.map(str::to_owned);
    let known = cx.default_global::<KnownHostAgents>();
    known.unanswered.remove(&host);
    let finding = client.find_agents();
    cx.spawn(async move |cx| match finding.await {
        Ok(agents) => cx.update(|cx| {
            if let Some(reason) = &agents.fallback_reason {
                log_error("reading the login shell's PATH", reason);
            }
            hear_agents(host, agents, cx);
        }),
        Err(error) => {
            log_error("finding the agents a host has", &error);
            cx.update(|cx| hear_no_answer(host, cx));
        }
    })
    .detach();
}

fn hear_no_answer(host: Option<HostName>, cx: &mut App) {
    let known = cx.default_global::<KnownHostAgents>();
    known.unanswered.insert(host);
}

/// For a list of the host's agents as it opens: only a scan that failed runs again.
pub(crate) fn find_agents_if_unanswered(host: Option<&str>, cx: &mut App) {
    if is_unanswered(host, cx)
        && let Some(client) = Hosts::client(host, cx)
    {
        find_agents(host, &client, cx);
    }
}

fn is_unanswered(host: Option<&str>, cx: &App) -> bool {
    cx.try_global::<KnownHostAgents>()
        .is_some_and(|known| known.unanswered.contains(&host.map(str::to_owned)))
}

pub(crate) fn hear_agents(host: Option<HostName>, agents: HostAgents, cx: &mut App) {
    let known = cx.default_global::<KnownHostAgents>();
    known.unanswered.remove(&host);
    known.found.insert(host, agents);
    cx.refresh_windows();
}

/// `None` until the host has answered.
pub(crate) fn known_agents<'a>(host: Option<&str>, cx: &'a App) -> Option<&'a HostAgents> {
    cx.try_global::<KnownHostAgents>()?
        .found
        .get(&host.map(str::to_owned))
}

/// The login shell's name, which says how a custom line is quoted: the
/// host's where it has answered, else this machine's `$SHELL`, else `sh`.
pub(crate) fn shell_name(host: Option<&str>, cx: &App) -> String {
    let shell = known_agents(host, cx)
        .map(|agents| agents.shell.clone())
        .or_else(|| {
            host.is_none()
                .then(|| std::env::var_os("SHELL").map(Into::into))
                .flatten()
        });
    shell
        .as_deref()
        .and_then(Path::file_name)
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "sh".to_owned())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use gpui::TestAppContext;

    use super::*;

    #[test]
    fn a_host_whose_scan_failed_is_asked_again_until_it_answers_and_no_other_host_is() {
        let cx = TestAppContext::single();
        let agents = HostAgents {
            shell: PathBuf::from("/bin/zsh"),
            installed: vec!["claude".to_owned()],
            fallback_reason: None,
        };
        cx.update(|cx| {
            assert!(!is_unanswered(Some("box"), cx));
            hear_no_answer(Some("box".to_owned()), cx);
            find_agents_if_unanswered(Some("box"), cx);
            assert!(is_unanswered(Some("box"), cx));
            assert!(!is_unanswered(None, cx));

            hear_agents(Some("box".to_owned()), agents, cx);

            assert!(!is_unanswered(Some("box"), cx));
        });
    }
}
