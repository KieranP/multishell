//! Which agents each host can start, as its daemon found them on its login
//! shell's PATH: asked once a connection, kept for the run.

use std::collections::HashMap;
use std::path::Path;

use gpui::{App, Global};
use multishell_core::model::project::HostName;
use multishell_daemon::{Client, HostAgents};

use crate::app::log_error;

/// By host, `None` for this machine.
#[derive(Default)]
struct KnownHostAgents(HashMap<Option<HostName>, HostAgents>);

impl Global for KnownHostAgents {}

/// The answer lands when the host's login shell has given it.
pub(crate) fn find_agents(host: Option<&str>, client: &Client, cx: &mut App) {
    let host = host.map(str::to_owned);
    let finding = client.find_agents();
    cx.spawn(async move |cx| match finding.await {
        Ok(agents) => cx.update(|cx| {
            if let Some(reason) = &agents.fallback_reason {
                log_error("reading the login shell's PATH", reason);
            }
            hear_agents(host, agents, cx);
        }),
        Err(error) => log_error("finding the agents a host has", &error),
    })
    .detach();
}

pub(crate) fn hear_agents(host: Option<HostName>, agents: HostAgents, cx: &mut App) {
    cx.default_global::<KnownHostAgents>()
        .0
        .insert(host, agents);
    cx.refresh_windows();
}

/// `None` until the host has answered.
pub(crate) fn known_agents<'a>(host: Option<&str>, cx: &'a App) -> Option<&'a HostAgents> {
    cx.try_global::<KnownHostAgents>()?
        .0
        .get(&host.map(str::to_owned))
}

/// The login shell's name, which says how a custom line is quoted: the
/// host's where it has answered, else this machine's `$SHELL`, else `sh`.
pub(super) fn shell_name(host: Option<&str>, cx: &App) -> String {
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
