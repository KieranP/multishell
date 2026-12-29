//! `ui show pull-request` and `ci`, and `debug services`: a row's glyph clicked, and answers in
//! place of `gh` and `circleci`. See docs/design/services/debug-stand-in.md.

use gpui::App;
use multishell_core::shared::files_panel::ServicePage;
use multishell_daemon::control::{ControlRefusal, WorktreeControlId, control_id};
use multishell_services::ServiceStandIn;

use super::lookups::{named_worktree_or_in_view, require_main_window};
use super::pending_answer::PendingAnswer;
use crate::files_panel::show_panel_page_of;
use crate::workspace_state::listed_worktree;
use crate::{services, settings};

pub(super) fn show_page(
    page: ServicePage,
    worktree: Option<&WorktreeControlId>,
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    let worktree = named_worktree_or_in_view(worktree, cx)?;
    require_main_window(cx)?;
    let has_glyph = listed_worktree(&worktree, cx)
        .map(|worktree| services::marks_of(worktree, cx))
        .is_some_and(|marks| match page {
            ServicePage::CiRuns => marks.ci_run.is_some(),
            ServicePage::PullRequest => marks.pull_request.is_some(),
        });
    if !has_glyph {
        let id = control_id::worktree(&worktree);
        return Err(ControlRefusal::NoServicePage { page, id });
    }
    show_panel_page_of(&worktree, page.files_panel_mode(), cx);
    Ok(())
}

/// Replied once what is in view is read through it, so a listing asked for next
/// shows it. No `json` is a clear.
pub(super) fn stand_in(json: Option<&str>, pending: PendingAnswer, cx: &mut App) {
    let reading = change_what_answers(json, cx);
    pending.answer_with(cx, async move |_| {
        reading?.await;
        Ok(())
    });
}

fn change_what_answers(
    json: Option<&str>,
    cx: &mut App,
) -> Result<impl Future<Output = ()> + use<>, ControlRefusal> {
    let stand_in = json.map(ServiceStandIn::parse).transpose();
    let stand_in = stand_in.map_err(|unreadable| ControlRefusal::ServiceStandInUnreadable {
        reason: unreadable.to_string(),
    })?;
    let reading = services::stand_in(stand_in, cx);
    settings::service_tools_changed(cx);
    Ok(reading)
}

#[cfg(test)]
mod tests;
