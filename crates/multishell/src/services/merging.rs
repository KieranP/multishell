//! Merge, Merge When Ready and Cancel Auto-Merge: a form asked before the first
//! two, one write sent for each, and the hold on both until the list shows it.
//! See Docs/design/services/create-and-merge.md.

#[cfg(not(test))]
mod daemon_calls;
#[cfg(test)]
pub(crate) mod fake_daemon_calls;

use std::collections::HashMap;

use gpui::{App, Global};
use multishell_core::model::project::ProjectId;
use multishell_core::model::settings::ServiceIntegration;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_daemon::{
    ClientError, MergeMethod, PullRequest, PullRequestWrite, PullRequestWriteEnd, WriteNumber,
};

#[cfg(not(test))]
use daemon_calls::{read_options, send_write};
#[cfg(test)]
use fake_daemon_calls::{read_options, send_write};

use super::merge_path::{MergeAction, MergePathEnd, merge_path};
use super::page_readings::checks_of;
use super::pending_merge::{PendingMerge, SentMerge};
use super::wording::failure_text;
use super::{heard_of_project, of_worktree, service_name};
use crate::hosts::Hosts;
use crate::words::t;
use crate::workspace::alert_in_main_window;
use crate::workspace_state::saved_workspace;

#[derive(Default)]
struct Merges {
    openings: u64,
    forms: HashMap<WorktreeId, PendingMerge>,
    cancellations: HashMap<WorktreeId, AutoMergeCancellation>,
}

impl Global for Merges {}

struct AutoMergeCancellation {
    attempt: u64,
    page: String,
    /// `None` until the host answers.
    shown_by: Option<WriteNumber>,
}

/// What became of a write, as far as the app can tell.
enum WriteOutcome {
    Accepted(WriteNumber),
    Refused(String),
    /// The host may have done it.
    Unanswered(WriteNumber),
}

#[derive(Clone, Copy)]
enum WriteKind {
    Merge,
    MergeWhenReady,
    CancelAutoMerge,
}

fn listed<'a>(worktree: &WorktreeId, cx: &'a App) -> Option<&'a Worktree> {
    saved_workspace(cx)?.worktree(worktree)
}

fn shown_pull_request<'a>(worktree: &Worktree, cx: &'a App) -> Option<&'a PullRequest> {
    of_worktree(worktree, cx)?.pull_request.as_ref()
}

/// The form in place of the page; one for another pull request, as after a
/// checkout, is none of this one's.
pub(crate) fn pending_merge<'a>(worktree: &Worktree, cx: &'a App) -> Option<&'a PendingMerge> {
    let form = cx.try_global::<Merges>()?.forms.get(worktree.id())?;
    let shown = shown_pull_request(worktree, cx)?;
    (!form.is_hidden() && form.page == shown.url).then_some(form)
}

pub(super) fn sent_merge(worktree: &Worktree, page: &str, cx: &App) -> Option<SentMerge> {
    let form = cx.try_global::<Merges>()?.forms.get(worktree.id())?;
    form.sent_of(page)
}

pub(crate) fn is_cancelling_auto_merge(worktree: &Worktree, cx: &App) -> bool {
    let shown = shown_pull_request(worktree, cx);
    cx.try_global::<Merges>()
        .and_then(|it| it.cancellations.get(worktree.id()))
        .is_some_and(|it| shown.is_some_and(|shown| shown.url == it.page))
}

/// The button at the merge path's end, judged again as it is clicked.
pub(crate) fn perform_merge_action(worktree: &WorktreeId, action: MergeAction, cx: &mut App) {
    let Some(entry) = listed(worktree, cx) else {
        return;
    };
    let Some(shown) = shown_pull_request(entry, cx) else {
        return;
    };
    if merge_path(shown, entry, false, cx).end != MergePathEnd::Offers(action) {
        return;
    }
    let (shown, project) = (shown.clone(), entry.project_id.clone());
    match action {
        MergeAction::Merge | MergeAction::MergeWhenReady => {
            if pending_merge(entry, cx).is_none() {
                let waits_for_checks = action == MergeAction::MergeWhenReady;
                open_form(worktree.clone(), project, &shown, waits_for_checks, cx);
            }
        }
        MergeAction::CancelAutoMerge => cancel_auto_merge(worktree.clone(), project, &shown, cx),
    }
}

fn next_opening(cx: &mut App) -> u64 {
    let merges = cx.default_global::<Merges>();
    merges.openings += 1;
    merges.openings
}

fn open_form(
    worktree: WorktreeId,
    project: ProjectId,
    shown: &PullRequest,
    waits_for_checks: bool,
    cx: &mut App,
) {
    let opening = next_opening(cx);
    let form = PendingMerge::new(shown, waits_for_checks, opening);
    cx.default_global::<Merges>()
        .forms
        .insert(worktree.clone(), form);
    cx.refresh_windows();
    let client = Hosts::of_project(&project, cx);
    let (page, number) = (shown.url.clone(), shown.number);
    cx.spawn(async move |cx| {
        let answer = read_options(client, project, page, number, cx).await;
        cx.update(|cx| {
            // Cancelled, or turned back by a push, while the host answered.
            change_form(&worktree, Some(opening), cx, |form| {
                form.take_options(answer);
            });
        });
    })
    .detach();
}

/// The form of `worktree`, where it is still the same opening.
fn change_form(
    worktree: &WorktreeId,
    opening: Option<u64>,
    cx: &mut App,
    change: impl FnOnce(&mut PendingMerge),
) {
    let form = cx.default_global::<Merges>().forms.get_mut(worktree);
    if let Some(form) = form
        && opening.is_none_or(|it| it == form.opening)
    {
        change(form);
        cx.refresh_windows();
    }
}

/// As `change_form`, for the one on screen.
fn change_shown_form(worktree: &WorktreeId, cx: &mut App, change: impl FnOnce(&mut PendingMerge)) {
    let opening = listed(worktree, cx)
        .and_then(|it| pending_merge(it, cx))
        .map(|it| it.opening);
    if opening.is_some() {
        change_form(worktree, opening, cx, change);
    }
}

pub(crate) fn choose_merge_method(worktree: &WorktreeId, method: MergeMethod, cx: &mut App) {
    change_shown_form(worktree, cx, |form| form.choose(method));
}

pub(crate) fn set_merge_subject(worktree: &WorktreeId, subject: String, cx: &mut App) {
    change_shown_form(worktree, cx, |form| {
        form.edit_message(|it| it.subject = subject);
    });
}

pub(crate) fn set_merge_body(worktree: &WorktreeId, body: String, cx: &mut App) {
    change_shown_form(worktree, cx, |form| form.edit_message(|it| it.body = body));
}

pub(crate) fn restore_merge_message(worktree: &WorktreeId, cx: &mut App) {
    change_shown_form(worktree, cx, PendingMerge::restore_message);
}

/// Back to the page; a merge already sent is not called back.
pub(crate) fn dismiss_merge_form(worktree: &WorktreeId, cx: &mut App) {
    let is_shown = listed(worktree, cx).is_some_and(|it| pending_merge(it, cx).is_some());
    let forms = &mut cx.default_global::<Merges>().forms;
    if is_shown && let Some(form) = forms.remove(worktree) {
        if let Some(kept) = form.dismissed() {
            forms.insert(worktree.clone(), kept);
        }
        cx.refresh_windows();
    }
}

/// Sends the merge the form shows, once: the form takes no second click from
/// here until the host has refused it.
pub(crate) fn confirm_merge(worktree: &WorktreeId, cx: &mut App) {
    let Some((entry, form)) =
        listed(worktree, cx).and_then(|it| Some((it, pending_merge(it, cx)?)))
    else {
        return;
    };
    let Some(merge) = form.merge_to_send() else {
        return;
    };
    let (opening, page, number) = (form.opening, form.page.clone(), form.number);
    let kind = match form.waits_for_checks() {
        true => WriteKind::MergeWhenReady,
        false => WriteKind::Merge,
    };
    let (worktree, project) = (worktree.clone(), entry.project_id.clone());
    change_form(&worktree, Some(opening), cx, PendingMerge::begin_sending);
    let client = Hosts::of_project(&project, cx);
    cx.spawn(async move |cx| {
        let write = PullRequestWrite::Merge(merge);
        let answer = send_write(client, project.clone(), page, write, cx).await;
        cx.update(|cx| {
            let outcome = outcome_of(answer, &project, cx);
            change_form(&worktree, Some(opening), cx, |form| match &outcome {
                WriteOutcome::Accepted(number) => {
                    form.hold_until_shown(*number, SentMerge::Accepted)
                }
                WriteOutcome::Unanswered(number) => {
                    form.hold_until_shown(*number, SentMerge::Unanswered)
                }
                WriteOutcome::Refused(_) => form.take_refusal(),
            });
            tell(&outcome, kind, number, cx);
            weigh_merges(cx);
        });
    })
    .detach();
}

/// Asks nothing first: it only takes back a merge not yet made. Off until the
/// list shows it taken back, as a read begun before it would turn it back on.
fn cancel_auto_merge(worktree: WorktreeId, project: ProjectId, shown: &PullRequest, cx: &mut App) {
    if cx
        .default_global::<Merges>()
        .cancellations
        .contains_key(&worktree)
    {
        return;
    }
    let attempt = next_opening(cx);
    let cancellation = AutoMergeCancellation {
        attempt,
        page: shown.url.clone(),
        shown_by: None,
    };
    cx.default_global::<Merges>()
        .cancellations
        .insert(worktree.clone(), cancellation);
    cx.refresh_windows();
    let client = Hosts::of_project(&project, cx);
    let (page, number) = (shown.url.clone(), shown.number);
    cx.spawn(async move |cx| {
        let write = PullRequestWrite::CancelAutoMerge;
        let answer = send_write(client, project.clone(), page, write, cx).await;
        cx.update(|cx| {
            let outcome = outcome_of(answer, &project, cx);
            let cancellations = &mut cx.default_global::<Merges>().cancellations;
            // Dropped while the host answered, and perhaps clicked anew.
            if let Some(it) = cancellations.get_mut(&worktree)
                && it.attempt == attempt
            {
                match outcome {
                    WriteOutcome::Accepted(number) | WriteOutcome::Unanswered(number) => {
                        it.shown_by = Some(number);
                    }
                    WriteOutcome::Refused(_) => {
                        cancellations.remove(&worktree);
                    }
                }
            }
            tell(&outcome, WriteKind::CancelAutoMerge, number, cx);
            weigh_merges(cx);
            cx.refresh_windows();
        });
    })
    .detach();
}

fn outcome_of(
    answer: Result<PullRequestWriteEnd, ClientError>,
    project: &ProjectId,
    cx: &App,
) -> WriteOutcome {
    match answer {
        Ok(PullRequestWriteEnd::Accepted(number)) => WriteOutcome::Accepted(number),
        Ok(PullRequestWriteEnd::Unanswered(number)) => WriteOutcome::Unanswered(number),
        Ok(PullRequestWriteEnd::Refused(failure)) => {
            WriteOutcome::Refused(failure_text(&failure, ServiceIntegration::GitHub))
        }
        Ok(PullRequestWriteEnd::AlreadyUnderWay) => {
            WriteOutcome::Refused(t!("error-merge-already-under-way"))
        }
        Err(error @ ClientError::Refused(_)) => WriteOutcome::Refused(error.to_string()),
        // The write goes on there without the connection, and the next one's
        // reads are numbered past every write before it.
        Err(_) => WriteOutcome::Unanswered(writes_read_through(project, cx) + 1),
    }
}

fn writes_read_through(project: &ProjectId, cx: &App) -> WriteNumber {
    heard_of_project(project, cx)
        .map(|it| it.writes_read_through)
        .unwrap_or_default()
}

fn tell(outcome: &WriteOutcome, kind: WriteKind, number: u64, cx: &mut App) {
    let number = number.to_string();
    let (title, message) = match outcome {
        WriteOutcome::Accepted(_) => return,
        WriteOutcome::Refused(reason) => {
            let title = match kind {
                WriteKind::Merge => t!("error-pull-request-not-merged", number = number),
                WriteKind::MergeWhenReady => {
                    t!("error-auto-merge-not-turned-on", number = number)
                }
                WriteKind::CancelAutoMerge => {
                    t!("error-auto-merge-not-cancelled", number = number)
                }
            };
            (title, reason.clone())
        }
        WriteOutcome::Unanswered(_) => {
            let service = service_name(ServiceIntegration::GitHub);
            let message = match kind {
                WriteKind::Merge => t!("error-merge-unanswered"),
                WriteKind::MergeWhenReady => t!("error-auto-merge-unanswered"),
                WriteKind::CancelAutoMerge => t!("error-auto-merge-cancel-unanswered"),
            };
            let title = t!(
                "error-write-unanswered-title",
                service = service,
                number = number
            );
            (title, message)
        }
    };
    alert_in_main_window(&title, &message, cx);
}

/// Weighs each form and cancel where the list, the checks or the worktrees
/// change, never as one is drawn: one dropped must not come back.
pub(super) fn weigh_merges(cx: &mut App) {
    let Some(merges) = cx.try_global::<Merges>() else {
        return;
    };
    if merges.forms.is_empty() && merges.cancellations.is_empty() {
        return;
    }
    let mut forms = HashMap::new();
    for (id, form) in &merges.forms {
        if let Some(worktree) = listed(id, cx)
            && is_host_turned_on(worktree, cx)
            && let Some(kept) = weighed_form(form, worktree, cx)
        {
            forms.insert(id.clone(), kept);
        }
    }
    let ended: Vec<WorktreeId> = merges
        .cancellations
        .iter()
        .filter(|(id, cancellation)| {
            !listed(id, cx).is_some_and(|worktree| {
                is_host_turned_on(worktree, cx) && stands(cancellation, worktree, cx)
            })
        })
        .map(|(id, _)| id.clone())
        .collect();
    let merges = cx.default_global::<Merges>();
    merges.forms = forms;
    merges
        .cancellations
        .retain(|worktree, _| !ended.contains(worktree));
}

fn weighed_form(form: &PendingMerge, worktree: &Worktree, cx: &App) -> Option<PendingMerge> {
    let heard = heard_of_project(&worktree.project_id, cx);
    let has_list = heard
        .and_then(|it| it.pull_requests)
        .is_some_and(|it| it.has_answered);
    // A host just connected to has read nothing yet, which is no news of it.
    if !has_list {
        return Some(form.clone());
    }
    let shown = shown_pull_request(worktree, cx);
    let checks = shown.and_then(|it| checks_of(it, worktree, cx)?.checks.as_deref());
    let read_through = writes_read_through(&worktree.project_id, cx);
    form.clone().weighed(shown, checks, read_through)
}

fn stands(cancellation: &AutoMergeCancellation, worktree: &Worktree, cx: &App) -> bool {
    let is_shown_off = shown_pull_request(worktree, cx)
        .is_some_and(|it| it.url == cancellation.page && !it.auto_merges_when_ready);
    let is_settled = cancellation
        .shown_by
        .is_some_and(|it| writes_read_through(&worktree.project_id, cx) >= it);
    !is_shown_off && !is_settled
}

fn is_host_turned_on(worktree: &Worktree, cx: &App) -> bool {
    saved_workspace(cx)
        .and_then(|workspace| workspace.project(&worktree.project_id))
        .is_some_and(|project| project.settings.enables(ServiceIntegration::GitHub))
}

#[cfg(test)]
mod tests;
