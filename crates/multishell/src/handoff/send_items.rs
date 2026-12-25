//! The end of a page's Send: its note handed over, then its items marked sent
//! or why none went said over the foot. See docs/design/services/send-feedback.md.

use gpui::{AsyncWindowContext, WeakEntity};

use super::choices::SendableItem;
use super::handoff_state::note_miss;
use super::recipients::HandoffRecipient;
use super::send_outcome::{NotSent, Sent};
use super::worktree_choices::mark_items_sent;
use super::{Handoff, HandoffFailure};
use crate::files_panel::PanelPage;
use crate::workspace::Workspace;

pub(crate) async fn send_items(
    page: PanelPage,
    handoff: Handoff,
    items: &[SendableItem],
    recipient: HandoffRecipient,
    takes_keyboard: bool,
    workspace: &WeakEntity<Workspace>,
    cx: &mut AsyncWindowContext,
) -> Result<Sent, NotSent> {
    let handing_over = workspace.update_in(cx, |workspace, window, cx| {
        workspace.hand_over(handoff, recipient.clone(), takes_keyboard, window, cx)
    });
    let handed_over = match handing_over {
        Ok(handing_over) => handing_over.await,
        Err(_window_closed) => Err(HandoffFailure::NotPasted),
    };
    if let Err(failure) = handed_over {
        let _app_gone = cx.update(|_, cx| note_miss(&failure, &recipient, page, cx));
        return Err(NotSent::NotHandedOver(recipient.pane, failure));
    }
    let (worktree, agent_name) = (&recipient.worktree, &recipient.agent_name);
    let _app_gone = cx.update(|_, cx| mark_items_sent(page, worktree, items, agent_name, cx));
    Ok(Sent {
        item_count: items.len(),
        recipient,
    })
}
