//! `ui show pull-request` and `ci`, and `debug services`: a row's glyph clicked,
//! and answers in place of `gh` and `circleci`. See
//! Docs/design/services/debug-stand-in.md.

use gpui::App;
use multishell_core::shared::files_panel::ServicePage;
use multishell_daemon::control::{ControlRefusal, ControlReply, control_id};
use multishell_daemon::{Client, ServiceStandIn, WindowAsk};

use super::{main_window, named_or_in_view, no_window};
use crate::hosts::Hosts;
use crate::services;
use crate::settings;
use crate::sidebar::show_panel_page_of;
use crate::workspace_state::saved_workspace;

pub(super) fn show_page(page: ServicePage, worktree: Option<&str>, cx: &mut App) -> ControlReply {
    let worktree = match named_or_in_view(worktree, cx) {
        Ok(worktree) => worktree,
        Err(refusal) => return ControlReply::refused(refusal),
    };
    if main_window(cx).is_none() {
        return no_window();
    }
    let has_glyph = saved_workspace(cx)
        .and_then(|workspace| workspace.worktree(&worktree))
        .map(|worktree| services::marks_of(worktree, cx))
        .is_some_and(|marks| match page {
            ServicePage::CiRuns => marks.ci_run.is_some(),
            ServicePage::PullRequest => marks.pull_request.is_some(),
        });
    if !has_glyph {
        let id = control_id::worktree(&worktree.display().to_string());
        return ControlReply::refused(ControlRefusal::NoServicePage { page, id });
    }
    show_panel_page_of(&worktree, page.files_panel_mode(), cx);
    ControlReply::done()
}

/// Replied once what is in view is read through it, so a listing asked for next
/// shows it. No `json` is a clear.
pub(super) fn stand_in(json: Option<&str>, ask: WindowAsk, client: Client, cx: &mut App) {
    let reading = match change_what_answers(json, cx) {
        Ok(reading) => reading,
        Err(refusal) => return client.answer_window_request(ask, ControlReply::refused(refusal)),
    };
    cx.spawn(async move |_| {
        reading.await;
        client.answer_window_request(ask, ControlReply::done());
    })
    .detach();
}

fn change_what_answers(
    json: Option<&str>,
    cx: &mut App,
) -> Result<impl Future<Output = ()> + use<>, ControlRefusal> {
    let stand_in = json.map(ServiceStandIn::parse).transpose();
    let stand_in = stand_in.map_err(|unreadable| ControlRefusal::ServiceStandInUnreadable {
        reason: unreadable.to_string(),
    })?;
    let reading = Hosts::stand_in_services(stand_in, cx);
    settings::service_tools_changed(cx);
    Ok(reading)
}

#[cfg(test)]
mod tests;
