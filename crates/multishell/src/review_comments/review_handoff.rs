//! Sending a worktree's review: every comment waiting, in one note for the
//! agent. See Docs/design/files/review-comments.md.

use std::time::SystemTime;

use gpui::{App, Context, Task, Window};
use multishell_core::model::review_comment::{DiffSide, ReviewComment};
use multishell_core::model::settings::ChangeScope;
use multishell_core::model::worktree::WorktreeId;

use super::review_groups::review_groups;
use super::{SendReceipt, begin_sending, comments_in, mark_sent, pending_count, receipt_of};
use crate::files_panel::PanelPage;
use crate::handoff::handoff_state::{forget_miss, note_miss};
use crate::handoff::note_text::{NoteEntry, note_file_name, note_text};
use crate::handoff::recipients::HandoffRecipient;
use crate::handoff::send_foot::SendOffer;
use crate::handoff::{Handoff, HandoffFailure};
use crate::words::t;
use crate::workspace::{Workspace, alert};
use crate::workspace_state::saved_workspace;
use crate::worktrees::display_name;

/// What the Review page's foot offers. A receipt speaks of comments still
/// listed, so Clear sent ends it.
pub(crate) fn review_offer(worktree: &WorktreeId, cx: &App) -> SendOffer {
    let pending = pending_count(worktree, cx);
    if pending > 0 {
        return SendOffer::ToSend(Some(t!("review-comments-to-send", count = pending)));
    }
    let receipt = receipt_of(worktree, cx).filter(|_| !comments_in(worktree, cx).is_empty());
    match receipt {
        Some(SendReceipt { count, agent_name }) => SendOffer::Sent(t!(
            "handoff-sent-summary",
            items = t!("review-comment-count", count = *count),
            agent = agent_name.as_str()
        )),
        None => SendOffer::ToSend(None),
    }
}

impl Workspace {
    /// The page's Send, which says in an alert why its file was not written.
    pub(crate) fn send_review_from_page(
        &mut self,
        recipient: HandoffRecipient,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let sending = self.send_review_noting_miss(recipient, true, window, cx);
        cx.spawn(async move |_, cx| {
            if let Err(HandoffFailure::NotWritten(words)) = sending.await {
                cx.update(|cx| alert(&words, cx));
            }
        })
        .detach();
    }

    /// As `send_review`, its miss said over the page's foot.
    pub(crate) fn send_review_noting_miss(
        &mut self,
        recipient: HandoffRecipient,
        takes_keyboard: bool,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Task<Result<usize, HandoffFailure>> {
        forget_miss(PanelPage::Review, &recipient.worktree, cx);
        let sending = self.send_review(recipient.clone(), takes_keyboard, window, cx);
        cx.spawn(async move |_, cx| {
            let sent = sending.await;
            if let Err(failure) = &sent {
                cx.update(|cx| note_miss(failure, &recipient, PanelPage::Review, cx));
            }
            sent
        })
    }

    /// Answers how many comments went: 0 with none waiting, or while an
    /// earlier Send of them is under way. Dropping the task stops it.
    pub(crate) fn send_review(
        &mut self,
        recipient: HandoffRecipient,
        takes_keyboard: bool,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Task<Result<usize, HandoffFailure>> {
        let worktree = recipient.worktree.clone();
        let comments = comments_in(&worktree, cx).iter();
        let pending: Vec<_> = comments.filter(|it| it.is_pending()).cloned().collect();
        let name = saved_workspace(cx).and_then(|workspace| {
            let listed = workspace.worktree(&worktree)?;
            Some(display_name(workspace, listed))
        });
        let Some(name) = name.filter(|_| !pending.is_empty()) else {
            return Task::ready(Ok(0));
        };
        let Some(under_way) = begin_sending(&worktree, cx) else {
            return Task::ready(Ok(0));
        };
        let agent_name = recipient.agent_name.clone();
        let handoff = review_handoff(&pending, &name);
        let handing_over = self.hand_over(handoff, recipient, takes_keyboard, window, cx);
        cx.spawn(async move |_, cx| {
            handing_over.await?;
            cx.update(|cx| mark_sent(&pending, &worktree, &agent_name, SystemTime::now(), cx));
            drop(under_way);
            Ok(pending.len())
        })
    }
}

fn review_handoff(pending: &[ReviewComment], worktree_name: &str) -> Handoff {
    let groups = review_groups(pending);
    let in_order = groups.iter().flat_map(|group| &group.comments);
    let entries: Vec<NoteEntry> = in_order.map(entry).collect();
    Handoff {
        file_name: note_file_name("review", worktree_name),
        document: note_text(&t!("review-handoff-introduction"), &entries),
        sentence: |path| t!("review-handoff-sentence", path = path),
    }
}

fn entry(comment: &ReviewComment) -> NoteEntry {
    let (first, last) = comment.lines().clone().into_inner();
    let lines = match first == last {
        true => first.to_string(),
        false => format!("{first}-{last}"),
    };
    // HEAD and the base branch number removed lines differently, so it says whose.
    let place = match (comment.side, comment.scope) {
        (DiffSide::OnDisk, _) => lines,
        (DiffSide::Committed, ChangeScope::Modified) => {
            t!("review-handoff-removed-lines-head", lines = lines)
        }
        (DiffSide::Committed, ChangeScope::Branch) => {
            t!("review-handoff-removed-lines-base", lines = lines)
        }
    };
    let caveat = comment.has_changed_lines();
    NoteEntry {
        heading: format!("{}:{place}", comment.path),
        caveat: caveat.then(|| t!("review-handoff-lines-changed")),
        quote: comment.quote.clone(),
        text: comment.text().to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTRODUCTION: &str = "Address each review comment below. Each names a file and lines \
in this worktree, quotes the code it is about, and says what to change.";

    fn comment(side: DiffSide, lines: (u32, u32), quote: &[&str], text: &str) -> ReviewComment {
        ReviewComment::new(
            "src/a.rs".to_owned(),
            side,
            ChangeScope::Modified,
            lines.0..=lines.1,
            quote.iter().map(|it| (*it).to_owned()).collect(),
            text.to_owned(),
        )
    }

    #[test]
    fn the_note_quotes_each_comments_lines_indented_under_its_file_and_lines() {
        let added = comment(
            DiffSide::OnDisk,
            (8, 10),
            &["if a {", "    b();", "}"],
            "Use a guard.",
        );
        let removed = comment(DiffSide::Committed, (8, 8), &["b();"], "Keep the call.");

        let handoff = review_handoff(&[added, removed], "kp/scope");

        assert_eq!(handoff.file_name, "review-kp-scope.md");
        assert_eq!(
            handoff.document,
            format!(
                "{INTRODUCTION}\n
## src/a.rs:removed 8 from HEAD

    b();

Keep the call.

## src/a.rs:8-10

    if a {{
        b();
    }}

Use a guard.
"
            )
        );
        assert_eq!(
            (handoff.sentence)("/tmp/a.md"),
            "Address the review comments in /tmp/a.md"
        );
    }

    #[test]
    fn a_comment_whose_lines_changed_says_so_and_a_branchs_removed_lines_are_the_bases() {
        let mut moved = comment(DiffSide::OnDisk, (4, 4), &["old"], "Fix it.");
        moved.note_lines_changed();
        let mut removed = comment(DiffSide::Committed, (4, 5), &["x", "y"], "Why?");
        removed.scope = ChangeScope::Branch;

        assert_eq!(
            entry(&moved).caveat.as_deref(),
            Some("These lines have changed since this comment was written.")
        );
        assert_eq!(entry(&removed).caveat, None);
        assert_eq!(
            entry(&removed).heading,
            "src/a.rs:removed 4-5 from the base branch"
        );
    }

    #[test]
    fn a_long_worktree_name_still_makes_a_file_name_the_disk_takes() {
        let name = review_handoff(&[], &"\u{e9}".repeat(300)).file_name;

        assert!(name.len() <= 255);
        assert!(name.ends_with(".md"));
    }
}
