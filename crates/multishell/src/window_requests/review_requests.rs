//! `review` `list`, `add`, `send` and `clear`: the Review page's list, a
//! composer's Add, Send and Clear sent. See docs/design/files/review-comments.md.

use gpui::{App, AsyncApp, Entity};
use multishell_core::model::review_comment::{DiffSide, ReviewComment, ReviewCommentState};
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::id::PaneId;
use multishell_daemon::control::{
    ControlRefusal, ControlReply, ReviewCommentOrder, WorktreeControlId, control_id,
};
use serde_json::{Value, json};
use uuid::Uuid;

use super::file_tab_requests::{FileTabView, bar_refusal, reach_file_tab, refusal_to_show_reached};
use super::handoff_requests::hand_over_refusal;
use super::json_reply;
use super::pending_answer::PendingAnswer;
use super::worktree_requests::named_or_in_view;
use crate::files::{FileTab, HostsReviewCards, UncommentableLines, comment_on_lines};
use crate::files_panel::PanelPage;
use crate::handoff::send_outcome::SendTarget;
use crate::review_comments::review_groups::review_groups;
use crate::review_comments::{
    change_comments, clear_comments as clear_every_comment, clear_sent_comments, comments_in,
    pending_count,
};
use crate::workspace::{path_of_tab_showing, workspace_window};
use crate::workspace_state::{is_worktree_listed, saved_workspace};

pub(super) fn list_comments(
    worktree: Option<&WorktreeControlId>,
    cx: &App,
) -> Result<ControlReply, ControlRefusal> {
    named_or_in_view(worktree, cx).map(|worktree| listing_reply(&worktree, cx))
}

pub(super) fn clear_comments(
    worktree: Option<&WorktreeControlId>,
    sent_only: bool,
    cx: &mut App,
) -> Result<ControlReply, ControlRefusal> {
    let worktree = named_or_in_view(worktree, cx)?;
    match sent_only {
        true => clear_sent_comments(&worktree, cx),
        false => clear_every_comment(&worktree, cx),
    }
    Ok(listing_reply(&worktree, cx))
}

/// Replied once the file's tab has been read again.
pub(super) fn add_comment(order: ReviewCommentOrder, pending: PendingAnswer, cx: &App) {
    cx.spawn(async move |cx| {
        let added = add(&order, cx).await;
        let reply = cx.update(|cx| added.map(|worktree| listing_reply(&worktree, cx)));
        pending.answer(reply.into());
    })
    .detach();
}

/// Replied once the agent's prompt has the mention.
pub(super) fn send_review(
    worktree: Option<WorktreeControlId>,
    to: Option<Uuid>,
    pending: PendingAnswer,
    cx: &App,
) {
    cx.spawn(async move |cx| {
        let sent = send(worktree.as_ref(), to, cx).await;
        let reply = cx.update(|cx| sent.map(|worktree| listing_reply(&worktree, cx)));
        pending.answer(reply.into());
    })
    .detach();
}

/// Quoted from the file's own tab, as a comment written there is, and never
/// from the All changes tab.
async fn add(order: &ReviewCommentOrder, cx: &mut AsyncApp) -> Result<WorktreeId, ControlRefusal> {
    let worktree = cx.update(|cx| named_or_in_view(order.worktree.as_ref(), cx))?;
    let text = order.text.trim();
    if text.is_empty() {
        return Err(ControlRefusal::InvalidValue {
            key: "text".to_owned(),
            value: order.text.clone(),
        });
    }
    let path = cx
        .update(|cx| path_of_tab_showing(&worktree, &order.path, cx))
        .await;
    let no_tab = || ControlRefusal::NoReviewTab {
        path: order.path.clone(),
    };
    let tab = cx
        .update(|cx| {
            let mut tabs = saved_workspace(cx)?.file_tabs.iter();
            let tab = tabs.find(|tab| tab.worktree_id == worktree && tab.path == path)?;
            Some(tab.id.uuid())
        })
        .ok_or_else(no_tab)?;
    let view = cx.update(|cx| shown_file_tab(tab, cx))?;
    let reading = cx.update(|cx| view.update(cx, FileTab::read_afresh));
    if reading.await.is_err() {
        return Err(ControlRefusal::FileTabNotRead { id: tab });
    }
    cx.update(|cx| {
        let no_worktree = || ControlRefusal::NoWorktree {
            id: control_id::worktree(&worktree),
        };
        if !is_worktree_listed(&worktree, cx) {
            return Err(no_worktree());
        }
        let view = shown_file_tab(tab, cx)?.read(cx);
        if let Some(refusal) = view.refusal_to_act_on_rows() {
            return Err(bar_refusal(refusal, tab));
        }
        let rows = view.rows_of(&path).ok_or_else(no_tab)?;
        let scope = view.scope_read(cx);
        let comment = comment_on_lines(&rows.unified, &path, scope, order.side, order.lines, text)
            .map_err(|lines| uncommentable(&lines, &order.path))?;
        let is_added = change_comments(&worktree, cx, |comments| comments.push(comment));
        is_added.then(|| worktree.clone()).ok_or_else(no_worktree)
    })
}

/// The view of a file tab on screen; a hidden one holds no rows to quote.
fn shown_file_tab(id: Uuid, cx: &mut App) -> Result<Entity<FileTab>, ControlRefusal> {
    let handle = workspace_window(cx).ok_or(ControlRefusal::NoWindow {})?;
    let reached = reach_file_tab(id, cx)?;
    if let Some(refusal) = refusal_to_show_reached(id, &reached, cx) {
        return Err(refusal);
    }
    let view = handle
        .update(cx, |workspace, _, cx| reached.view(workspace, cx))
        .map_err(|_| ControlRefusal::NoWindow {})?;
    match view {
        Some(FileTabView::File(view)) => Ok(view),
        Some(FileTabView::AllChanges(_)) | None => Err(ControlRefusal::FileTabNotRead { id }),
    }
}

fn uncommentable(lines: &UncommentableLines, path: &str) -> ControlRefusal {
    let path = path.to_owned();
    match lines {
        UncommentableLines::NotHeld => ControlRefusal::NoReviewLines { path },
        UncommentableLines::NoneRemoved => ControlRefusal::NoRemovedLines { path },
    }
}

/// To the pane named, else the one the page's picker shows, the keyboard left
/// where it was as `panes paste` leaves it.
async fn send(
    worktree: Option<&WorktreeControlId>,
    to: Option<Uuid>,
    cx: &mut AsyncApp,
) -> Result<WorktreeId, ControlRefusal> {
    let worktree = cx.update(|cx| named_or_in_view(worktree, cx))?;
    let id = control_id::worktree(&worktree);
    let handle = cx.update(|cx| match pending_count(&worktree, cx) {
        0 => Err(ControlRefusal::NothingToSend { id: id.clone() }),
        _ => workspace_window(cx).ok_or(ControlRefusal::NoWindow {}),
    })?;
    let to = to.map(PaneId::from_uuid);
    let sending = cx.update(|cx| {
        handle
            .update(cx, |workspace, window, cx| {
                let to = SendTarget::Named(to);
                let recipient = workspace.recipient_of(&to, PanelPage::Review, &worktree, cx);
                let recipient =
                    recipient.map_err(|_| ControlRefusal::NoRecipient { id: id.clone() })?;
                let pane = recipient.pane;
                let sending = workspace.send_review_noting_miss(recipient, false, window, cx);
                Ok((pane, sending))
            })
            .unwrap_or(Err(ControlRefusal::NoWindow {}))
    });
    let (pane, sending) = sending?;
    match sending.await {
        // Cleared meanwhile, or on their way in a Send still under way.
        Ok(0) => Err(ControlRefusal::NothingToSend { id }),
        Ok(_) => Ok(worktree),
        Err(failure) => Err(hand_over_refusal(failure, pane)),
    }
}

fn listing_reply(worktree: &WorktreeId, cx: &App) -> ControlReply {
    json_reply(&listing(
        &control_id::worktree(worktree),
        comments_in(worktree, cx),
    ))
}

/// In the order Send writes them.
fn listing(worktree: &WorktreeControlId, comments: &[ReviewComment]) -> Value {
    let groups = review_groups(comments);
    let in_order = groups.iter().flat_map(|group| &group.comments);
    json!({
        "worktree": worktree,
        "comments": in_order.map(described).collect::<Vec<_>>(),
    })
}

fn described(comment: &ReviewComment) -> Value {
    let (state, agent) = match comment.state() {
        ReviewCommentState::Pending {} => ("pending", None),
        ReviewCommentState::Sent { agent_name, .. } => ("sent", Some(agent_name)),
        ReviewCommentState::Outdated { agent_name, .. } => ("outdated", Some(agent_name)),
    };
    let mut described = json!({
        "id": comment.id.to_string(),
        "path": comment.path,
        "isOnRemovedLines": comment.side == DiffSide::Committed,
        "firstLine": comment.lines().start(),
        "lastLine": comment.lines().end(),
        "state": state,
        "hasChangedLines": comment.has_changed_lines(),
        "text": comment.text(),
    });
    if let Some(agent) = agent {
        described["agent"] = json!(agent);
    }
    described
}

#[cfg(test)]
mod tests;
