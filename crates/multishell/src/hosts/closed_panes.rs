//! Ends the shells of panes closed here on the hosts they run on. Each close is owed, in the state
//! file, until its host answers it. See docs/develop/daemon/remote-hosts.md.

use std::collections::BTreeSet;

use gpui::{App, AsyncApp};
use multishell_core::model::project::HostName;
use multishell_core::shared::id::PaneId;
use multishell_daemon::{Client, ClientError};

use super::Hosts;
use crate::app::log_error;
use crate::workspace_state::{change, change_if_changed, saved_workspace, yields_to_running_copy};

/// None for a second copy, whose closed panes are still open in the running one.
pub(super) fn hosts_owed_closes(cx: &App) -> BTreeSet<HostName> {
    let workspace = saved_workspace(cx).filter(|_| !yields_to_running_copy(cx));
    let owed = workspace.into_iter().flat_map(|it| &it.owed_closes);
    owed.map(|it| it.host.clone()).collect()
}

/// For an open its pane did not outlast: the shell can have started after the host answered the
/// close the pane left. Nothing for a pane still in the store, as a quit leaves each.
pub(crate) fn owe_close(host: &str, pane: PaneId, cx: &mut App) {
    change_if_changed(cx, |store| store.owe_close(host, pane));
}

/// Of each host connected now; one away is sent its own once it is back.
pub(super) fn send_owed_closes(cx: &mut App) {
    for host in hosts_owed_closes(cx) {
        let Some(client) = Hosts::client(Some(&host), cx) else {
            continue;
        };
        if !cx.global_mut::<Hosts>().closing.insert(host.clone()) {
            continue;
        }
        cx.spawn(async move |cx| {
            let answered = close_all_owed(&host, &client, cx).await;
            if matches!(answered, Err(ClientError::Disconnected)) {
                client.closed().await;
            }
            cx.update(|cx| {
                cx.global_mut::<Hosts>().closing.remove(&host);
                match answered {
                    Ok(()) => {}
                    // The host may have been back before this heard its connection had gone.
                    Err(ClientError::Disconnected) => send_owed_closes(cx),
                    Err(error) => log_error("ending a closed pane's shell on a host", &error),
                }
            });
        })
        .detach();
    }
}

async fn close_all_owed(host: &str, client: &Client, cx: &mut AsyncApp) -> Result<(), ClientError> {
    loop {
        let owed = cx.update(|cx| closes_owed_to(host, cx));
        if owed.is_empty() {
            return Ok(());
        }
        let asked: Vec<_> = owed
            .into_iter()
            .map(|session| (session, client.close_pane(session.uuid())))
            .collect();
        let mut answered = Vec::with_capacity(asked.len());
        let mut failure = None;
        for (session, answer) in asked {
            match answer.await {
                Ok(()) => answered.push(session),
                Err(error) => failure = Some(error),
            }
        }
        if !answered.is_empty() {
            cx.update(|cx| change(cx, |store| store.forget_answered_closes(&answered)));
        }
        if let Some(error) = failure {
            return Err(error);
        }
    }
}

fn closes_owed_to(host: &str, cx: &App) -> Vec<PaneId> {
    let owed = saved_workspace(cx)
        .into_iter()
        .flat_map(|it| &it.owed_closes);
    owed.filter(|it| it.host == host)
        .map(|it| it.session_id)
        .collect()
}
