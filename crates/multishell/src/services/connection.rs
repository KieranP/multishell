//! What reads and writes at GitHub and CircleCI, from this machine for a project on any.

use gpui::{App, Global};
use multishell_core::model::project::ProjectId;
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::Client;
use multishell_services::{ServiceEvent, ServiceStandIn, ServicesHandle};
use tokio::runtime::Handle;
use tokio::sync::mpsc;

use super::{hear, hear_ci_page, hear_pull_request_page, hear_tools};

struct Connection(ServicesHandle);

impl Global for Connection {}

/// `local` is this machine's daemon, which answers for the projects on it.
pub(crate) fn start(runtime: Handle, local: Client, cx: &mut App) {
    keep(ServicesHandle::start(runtime), local, cx);
}

/// No tool is found, so no test reaches the account's own.
#[cfg(test)]
pub(crate) fn start_for_test(runtime: Handle, local: Client, cx: &mut App) {
    keep(ServicesHandle::start_finding_no_tool(runtime), local, cx);
}

fn keep(
    (services, events): (ServicesHandle, mpsc::Receiver<ServiceEvent>),
    local: Client,
    cx: &mut App,
) {
    services.host_connected(None, local);
    cx.set_global(Connection(services));
    hear_events(events, cx);
}

/// What the services read from now on, each drawn as it comes.
fn hear_events(mut events: mpsc::Receiver<ServiceEvent>, cx: &mut App) {
    cx.spawn(async move |cx| {
        while let Some(event) = events.recv().await {
            cx.update(|cx| {
                match event {
                    ServiceEvent::Tools(tools) => hear_tools(tools, cx),
                    ServiceEvent::Services { project, services } => {
                        hear(ProjectId::new(&project), services, cx);
                    }
                    ServiceEvent::PullRequestPage { worktree, reading } => {
                        hear_pull_request_page(WorktreeId::new(&worktree), reading, cx);
                    }
                    ServiceEvent::CiPage { worktree, reading } => {
                        hear_ci_page(WorktreeId::new(&worktree), reading, cx);
                    }
                }
                cx.refresh_windows();
            });
        }
    })
    .detach();
}

/// `None` where this machine's daemon did not start.
pub(crate) fn connection(cx: &App) -> Option<ServicesHandle> {
    Some(cx.try_global::<Connection>()?.0.clone())
}

/// `debug services stand-in` and `clear`: ended once what is in view is read again.
pub(crate) fn stand_in(
    stand_in: Option<ServiceStandIn>,
    cx: &App,
) -> impl Future<Output = ()> + use<> {
    let reading = connection(cx).map(|it| it.stand_in(stand_in));
    async move {
        if let Some(reading) = reading {
            reading.await;
        }
    }
}

pub(crate) fn is_stood_in_for(cx: &App) -> bool {
    cx.try_global::<Connection>()
        .is_some_and(|connection| connection.0.is_stood_in_for())
}
