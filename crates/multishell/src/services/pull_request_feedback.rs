//! What a pull request lists that Send can carry: its failing checks, then its
//! unresolved threads. See docs/design/services/send-feedback.md.

use gpui::App;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_services::{
    CheckLog, CiRunStatus, PullRequest, PullRequestCheck, PullRequestPageReading, ReviewThread,
};

use super::merge_path::{MergePath, MergeStep, MergeStepKind};
use super::page_readings::{checks_of, threads_of};
use super::pull_request_note::PullRequestFeedback;
use super::pull_request_page::{PullRequestPage, pull_request_page};
use crate::files_panel::PanelPage;
use crate::handoff::choices::{ItemChoices, ItemKey, ItemSource, SendableItem};
use crate::handoff::send_claim::send_phase;
use crate::handoff::send_foot::SendOffer;
use crate::handoff::worktree_choices::{change_choices, items_offer};
use crate::workspace_state::listed_worktree;

/// `None` for a check that did not fail. Only a required one starts checked.
fn check_item(pull_request: &PullRequest, check: &PullRequestCheck) -> Option<SendableItem> {
    (check.status == CiRunStatus::Failed).then(|| SendableItem {
        key: ItemKey::Check {
            pull_request: pull_request.number,
            name: super::check_name(check),
            link: check.link.clone(),
            head_commit: pull_request.head_commit.clone(),
        },
        starts_checked: check.is_required,
    })
}

/// One with a new comment is another item.
pub(crate) fn thread_item(thread: &ReviewThread) -> SendableItem {
    let newest = thread.replies.last().unwrap_or(&thread.first);
    SendableItem {
        key: ItemKey::Thread {
            id: thread.id.clone(),
            newest_comment: newest.id.clone(),
        },
        starts_checked: true,
    }
}

impl MergePath<'_> {
    pub(crate) fn check_item(&self, check: &PullRequestCheck) -> Option<SendableItem> {
        check_item(self.pull_request, check)
    }

    /// What the list under `step` would send, in its order.
    pub(crate) fn step_items(&self, step: MergeStep) -> Vec<SendableItem> {
        if step.kind == MergeStepKind::Checks {
            let checks = self.checks.unwrap_or_default().iter();
            return checks.filter_map(|it| self.check_item(it)).collect();
        }
        match self.lists_threads(step) {
            true => self.threads.iter().map(thread_item).collect(),
            false => Vec::new(),
        }
    }
}

/// The worktree and the pull request its page shows.
pub(super) fn shown_pull_request<'a>(
    worktree: &WorktreeId,
    cx: &'a App,
) -> Option<(&'a Worktree, &'a PullRequest)> {
    let worktree = listed_worktree(worktree, cx)?;
    match pull_request_page(worktree, cx) {
        PullRequestPage::PullRequest { shown, .. } => Some((worktree, shown)),
        _ => None,
    }
}

/// `None` until a read of its head's answers.
fn listed_checks<'a>(
    pull_request: &PullRequest,
    worktree: &Worktree,
    cx: &'a App,
) -> Option<&'a [PullRequestCheck]> {
    let checks = checks_of(pull_request, worktree, cx)?;
    checks.checks.answer.as_deref()
}

/// `None` until a read answers. A settled pull request lists none.
fn listed_threads<'a>(
    pull_request: &PullRequest,
    worktree: &Worktree,
    cx: &'a App,
) -> Option<&'a [ReviewThread]> {
    if pull_request.state.is_settled() {
        return Some(&[]);
    }
    let threads = threads_of(pull_request, worktree, cx)?;
    threads.threads.answer.as_deref()
}

/// The pull request page's, for its foot.
pub(crate) fn feedback_offer(worktree: &WorktreeId, cx: &App) -> SendOffer {
    if let Some(phase) = send_phase(PanelPage::PullRequest, worktree, cx) {
        return SendOffer::Reading(phase.words());
    }
    let Some((shown_in, pull_request)) = shown_pull_request(worktree, cx) else {
        return SendOffer::Nothing;
    };
    let checks = listed_checks(pull_request, shown_in, cx).unwrap_or_default();
    let threads = listed_threads(pull_request, shown_in, cx).unwrap_or_default();
    let checks = checks.iter().filter_map(|it| check_item(pull_request, it));
    let items: Vec<SendableItem> = checks.chain(threads.iter().map(thread_item)).collect();
    items_offer(PanelPage::PullRequest, worktree, &items, cx)
}

/// What the checked items of `reading` say, with no log read yet. Its checks are
/// of `pull_request`'s head.
pub(super) fn checked_feedback(
    pull_request: &PullRequest,
    reading: &PullRequestPageReading,
    choices: &ItemChoices,
) -> Vec<(SendableItem, PullRequestFeedback)> {
    let checks = reading
        .checks
        .as_ref()
        .and_then(|it| it.checks.answer.as_deref());
    let threads = reading
        .threads
        .as_ref()
        .and_then(|it| it.threads.answer.as_deref());
    let checks = checks.unwrap_or_default().iter().filter_map(|check| {
        let feedback = PullRequestFeedback::Check {
            check: check.clone(),
            head_commit: pull_request.head_commit.clone(),
            log: CheckLog::NotItsHosts,
        };
        Some((check_item(pull_request, check)?, feedback))
    });
    let threads = threads.unwrap_or_default().iter();
    checks
        .chain(threads.map(|it| (thread_item(it), PullRequestFeedback::Thread(it.clone()))))
        .filter(|(item, _)| choices.is_checked(item))
        .collect()
}

/// After a page read. A kind's choices are let go only once that kind
/// answered, so a failed read of one keeps its marks and lets the other's go.
pub(super) fn forget_unlisted_pull_request_choices(worktree: &WorktreeId, cx: &mut App) {
    let Some((listed_in, pull_request)) = shown_pull_request(worktree, cx) else {
        return;
    };
    let checks = listed_checks(pull_request, listed_in, cx).map(|checks| {
        let items = checks.iter().filter_map(|it| check_item(pull_request, it));
        items.collect::<Vec<_>>()
    });
    let threads = listed_threads(pull_request, listed_in, cx)
        .map(|threads| threads.iter().map(thread_item).collect::<Vec<_>>());
    change_choices(worktree, cx, |choices| {
        if let Some(checks) = checks {
            choices.keep_only(&checks, ItemSource::Checks);
        }
        if let Some(threads) = threads {
            choices.keep_only(&threads, ItemSource::Threads);
        }
    });
}
