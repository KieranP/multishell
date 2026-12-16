//! `review` `list`, `add`, `send` and `clear`: the Review page's list, a
//! composer's Add, Send and Clear sent. See Docs/design/files/review-comments.md.

use gpui::{App, AsyncApp, Entity};
use multishell_core::model::review_comment::{DiffSide, ReviewComment, ReviewCommentState};
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::id::SessionId;
use multishell_daemon::control::{
    ControlRefusal, ControlReply, ReviewCommentOrder, control_id, wire_uuid,
};
use multishell_daemon::{Client, WindowAsk};
use serde_json::{Value, json};
use uuid::Uuid;

use super::file_tab_requests::{FileTabView, bar_refusal, reach_file_tab, refusal_to_show_reached};
use super::{json_reply, known_worktree, main_window};
use crate::files::{FileTab, HostsReviewCards, UncommentableLines, comment_on_lines};
use crate::files_panel::PanelPage;
use crate::handoff::HandoffFailure;
use crate::handoff::handoff_state::{note_pane_gone, picked_recipient};
use crate::handoff::recipients::{HandoffRecipient, handoff_recipients};
use crate::review_comments::review_groups::review_groups;
use crate::review_comments::{
    change_comments, clear_comments as clear_every_comment, clear_sent_comments, comments_in,
    pending_count,
};
use crate::tabs::OpenPanes;
use crate::workspace::{path_of_tab_showing, worktree_in_view};
use crate::workspace_state::saved_workspace;

pub(super) fn list_comments(worktree: Option<&str>, cx: &App) -> ControlReply {
    listing_reply(named_or_in_view(worktree, cx), cx)
}

pub(super) fn clear_comments(
    worktree: Option<&str>,
    sent_only: bool,
    cx: &mut App,
) -> ControlReply {
    let found = named_or_in_view(worktree, cx);
    if let Ok(worktree) = &found {
        match sent_only {
            true => clear_sent_comments(worktree, cx),
            false => clear_every_comment(worktree, cx),
        }
    }
    listing_reply(found, cx)
}

/// Replied once the file's tab has been read again.
pub(super) fn add_comment(order: ReviewCommentOrder, ask: WindowAsk, client: Client, cx: &App) {
    cx.spawn(async move |cx| {
        let added = add(&order, cx).await;
        let reply = cx.update(|cx| listing_reply(added, cx));
        client.answer_window_request(ask, reply);
    })
    .detach();
}

/// Replied once the agent's prompt has the mention.
pub(super) fn send_review(
    worktree: Option<String>,
    to: Option<Uuid>,
    ask: WindowAsk,
    client: Client,
    cx: &App,
) {
    cx.spawn(async move |cx| {
        let sent = send(worktree.as_deref(), to, cx).await;
        let reply = cx.update(|cx| listing_reply(sent, cx));
        client.answer_window_request(ask, reply);
    })
    .detach();
}

fn named_or_in_view(id: Option<&str>, cx: &App) -> Result<WorktreeId, ControlRefusal> {
    match id {
        Some(id) => known_worktree(id, cx),
        None => worktree_in_view(cx)
            .cloned()
            .ok_or(ControlRefusal::NothingInView {}),
    }
}

/// Quoted from the file's own tab, as a comment written there is, and never
/// from the All changes tab.
async fn add(order: &ReviewCommentOrder, cx: &mut AsyncApp) -> Result<WorktreeId, ControlRefusal> {
    let worktree = cx.update(|cx| named_or_in_view(order.worktree_id.as_deref(), cx))?;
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
            id: worktree_control_id(&worktree),
        };
        if saved_workspace(cx).is_none_or(|it| it.worktree(&worktree).is_none()) {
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
    let handle = main_window(cx).ok_or(ControlRefusal::NoWindow {})?;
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
    worktree: Option<&str>,
    to: Option<Uuid>,
    cx: &mut AsyncApp,
) -> Result<WorktreeId, ControlRefusal> {
    let worktree = cx.update(|cx| named_or_in_view(worktree, cx))?;
    let id = worktree_control_id(&worktree);
    let handle = cx.update(|cx| match pending_count(&worktree, cx) {
        0 => Err(ControlRefusal::NothingToSend { id: id.clone() }),
        _ => main_window(cx).ok_or(ControlRefusal::NoWindow {}),
    })?;
    let to = to.map(SessionId::from_uuid);
    let sending = cx.update(|cx| {
        handle
            .update(cx, |workspace, window, cx| {
                let recipient = recipient_for(to, &worktree, workspace.panes().read(cx), cx);
                let Some(recipient) = recipient else {
                    note_if_closed(to, &worktree, cx);
                    return Err(ControlRefusal::NoRecipient { id: id.clone() });
                };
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
        Err(HandoffFailure::NotPasted) => Err(ControlRefusal::PaneNotLive { id: pane.uuid() }),
        Err(HandoffFailure::NotWritten(words)) => Err(ControlRefusal::Alert {
            title: words.title,
            message: words.message,
        }),
    }
}

/// `None` where the pane named has no agent in the worktree: a script's Send
/// never goes to another in its place.
fn recipient_for(
    named: Option<SessionId>,
    worktree: &WorktreeId,
    panes: &OpenPanes,
    cx: &App,
) -> Option<HandoffRecipient> {
    let recipients = handoff_recipients(worktree, panes, cx);
    let listed = match named {
        Some(pane) => recipients.iter().find(|it| it.recipient.pane == pane),
        None => picked_recipient(&recipients, worktree, cx),
    };
    listed.map(|it| it.recipient.clone())
}

fn note_if_closed(named: Option<SessionId>, worktree: &WorktreeId, cx: &mut App) {
    let is_closed = named.is_some_and(|pane| {
        saved_workspace(cx).is_some_and(|workspace| workspace.session(pane).is_none())
    });
    if is_closed {
        note_pane_gone(PanelPage::Review, worktree, cx);
    }
}

fn worktree_control_id(worktree: &WorktreeId) -> String {
    control_id::worktree(&worktree.display().to_string())
}

fn listing_reply(outcome: Result<WorktreeId, ControlRefusal>, cx: &App) -> ControlReply {
    match outcome {
        Ok(worktree) => json_reply(&listing(
            &worktree_control_id(&worktree),
            comments_in(&worktree, cx),
        )),
        Err(refusal) => ControlReply::refused(refusal),
    }
}

/// In the order Send writes them.
fn listing(worktree: &str, comments: &[ReviewComment]) -> Value {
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
        "id": wire_uuid::text(comment.id.uuid()),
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
