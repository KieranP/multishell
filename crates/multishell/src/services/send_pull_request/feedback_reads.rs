//! The checks and threads a Send picks from: the page's own while it keeps them
//! read, else read for the Send. See Docs/design/services/send-feedback.md.

use gpui::{App, AsyncApp};
use multishell_core::model::settings::ServiceIntegration;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::files_panel::ServicePage;
use multishell_daemon::{
    ClientError, PullRequest, PullRequestChecks, PullRequestPageParts, PullRequestPageReading,
    ReviewThreads, ServiceReadFailure,
};

#[cfg(not(test))]
use super::daemon_reads::read_pull_request_page;
#[cfg(test)]
use super::fake_daemon_reads::read_pull_request_page;
use crate::files_panel::{PanelPage, client_of};
use crate::git_state::keeps_page_read;
use crate::handoff::handoff_state::say_over_foot;
use crate::handoff::send_outcome::NotSent;
use crate::services::page_readings::{checks_of, threads_of};
use crate::services::wording::failure_text;
use crate::words::t;
use crate::workspace_state::saved_workspace;

/// Only `parts`, none where the page has yet to read it: a box nobody has seen
/// is not sent checked.
pub(super) async fn read_feedback(
    worktree: &WorktreeId,
    pull_request: &PullRequest,
    parts: PullRequestPageParts,
    cx: &mut AsyncApp,
) -> PullRequestPageReading {
    let parts = PullRequestPageParts {
        threads: parts.threads && !pull_request.state.is_settled(),
        ..parts
    };
    if let Some(on_page) = cx.update(|cx| read_by_page(worktree, pull_request, parts, cx)) {
        return on_page;
    }
    if !parts.checks && !parts.threads {
        return PullRequestPageReading::default();
    }
    let client = cx.update(|cx| client_of(worktree, cx));
    let read =
        read_pull_request_page(client, worktree.clone(), pull_request.clone(), parts, cx).await;
    read.unwrap_or_else(|error| unread(pull_request, parts, &error))
}

/// `None` where nothing keeps the page current.
fn read_by_page(
    worktree: &WorktreeId,
    pull_request: &PullRequest,
    parts: PullRequestPageParts,
    cx: &App,
) -> Option<PullRequestPageReading> {
    if !keeps_page_read(worktree, ServicePage::PullRequest, cx) {
        return None;
    }
    let worktree = saved_workspace(cx)?.worktree(worktree)?;
    let checks = checks_of(pull_request, worktree, cx).filter(|_| parts.checks);
    let threads = threads_of(pull_request, worktree, cx).filter(|_| parts.threads);
    Some(PullRequestPageReading {
        checks: checks.cloned(),
        threads: threads.cloned(),
    })
}

fn unread(
    pull_request: &PullRequest,
    parts: PullRequestPageParts,
    error: &ClientError,
) -> PullRequestPageReading {
    let failure = ServiceReadFailure::Said(error.to_string());
    PullRequestPageReading {
        checks: parts.checks.then(|| PullRequestChecks {
            pull_request: pull_request.number,
            head_commit: pull_request.head_commit.clone(),
            checks: None,
            failure: Some(failure.clone()),
        }),
        threads: parts.threads.then(|| ReviewThreads {
            pull_request: pull_request.number,
            threads: None,
            failure: Some(failure.clone()),
        }),
    }
}

/// Why a Send of `reading` had nothing to carry, a failed read said over the
/// page's foot and the checks' before the threads'.
pub(super) fn note_nothing_to_send(
    reading: &PullRequestPageReading,
    worktree: &WorktreeId,
    cx: &mut App,
) -> NotSent {
    let reason = |failure| failure_text(failure, ServiceIntegration::GitHub);
    let checks = reading.checks.as_ref().filter(|it| it.checks.is_none());
    let threads = reading.threads.as_ref().filter(|it| it.threads.is_none());
    let (miss, not_sent) = if let Some(failure) = checks.and_then(|it| it.failure.as_ref()) {
        let reason = reason(failure);
        (
            t!("panel-checks-not-read", reason = reason.as_str()),
            NotSent::ChecksNotRead(reason),
        )
    } else if let Some(failure) = threads.and_then(|it| it.failure.as_ref()) {
        let reason = reason(failure);
        (
            t!("panel-threads-not-read", reason = reason.as_str()),
            NotSent::ThreadsNotRead(reason),
        )
    } else {
        return NotSent::NothingChecked;
    };
    say_over_foot(PanelPage::PullRequest, worktree, miss, cx);
    not_sent
}
