//! Stands in for the daemon, which would run the account's own `gh`: a test sees
//! what is asked and answers when it wants to. A daemon that stands in for `gh`
//! runs none, so it is asked as the app asks it.

use gpui::{App, AsyncApp, Global};
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::{
    CheckLog, Client, ClientError, PullRequest, PullRequestCheck, PullRequestPageParts,
    PullRequestPageReading,
};
use tokio::sync::oneshot;

use super::daemon_reads;
use crate::hosts::Hosts;

type LogsAnswer = Result<Vec<CheckLog>, ClientError>;
type PageAnswer = Result<PullRequestPageReading, ClientError>;

struct AskedLogs {
    page: String,
    check_names: Vec<String>,
    answer: oneshot::Sender<LogsAnswer>,
}

#[derive(Default)]
struct FakeDaemonReads {
    logs: Vec<AskedLogs>,
    pages: Vec<(PullRequestPageParts, oneshot::Sender<PageAnswer>)>,
}

impl Global for FakeDaemonReads {}

pub(super) async fn read_check_logs(
    client: Option<Client>,
    worktree: WorktreeId,
    page: String,
    checks: Vec<PullRequestCheck>,
    cx: &mut AsyncApp,
) -> LogsAnswer {
    if cx.update(|cx| Hosts::are_services_stood_in_for(cx)) {
        return daemon_reads::read_check_logs(client, worktree, page, checks, cx).await;
    }
    let (answer, answered) = oneshot::channel();
    cx.update(|cx| {
        cx.default_global::<FakeDaemonReads>().logs.push(AskedLogs {
            page,
            check_names: checks.into_iter().map(|it| it.name).collect(),
            answer,
        });
    });
    answered.await.unwrap_or(Err(ClientError::Disconnected))
}

pub(super) async fn read_pull_request_page(
    client: Option<Client>,
    worktree: WorktreeId,
    pull_request: PullRequest,
    parts: PullRequestPageParts,
    cx: &mut AsyncApp,
) -> PageAnswer {
    if cx.update(|cx| Hosts::are_services_stood_in_for(cx)) {
        let reading =
            daemon_reads::read_pull_request_page(client, worktree, pull_request, parts, cx);
        return reading.await;
    }
    let (answer, answered) = oneshot::channel();
    cx.update(|cx| {
        let fake = cx.default_global::<FakeDaemonReads>();
        fake.pages.push((parts, answer));
    });
    answered.await.unwrap_or(Err(ClientError::Disconnected))
}

/// The page and check names of each read still unanswered.
pub(crate) fn asked_logs_for_test(cx: &App) -> Vec<(String, Vec<String>)> {
    let asked = cx.try_global::<FakeDaemonReads>().map(|it| it.logs.iter());
    asked
        .into_iter()
        .flatten()
        .map(|it| (it.page.clone(), it.check_names.clone()))
        .collect()
}

/// The oldest read still unanswered.
pub(crate) fn answer_logs_for_test(answer: LogsAnswer, cx: &mut App) {
    let asked = cx.default_global::<FakeDaemonReads>().logs.remove(0);
    let _send_stopped = asked.answer.send(answer);
}

/// The parts of each page read still unanswered.
pub(crate) fn asked_pages_for_test(cx: &App) -> Vec<PullRequestPageParts> {
    let asked = cx.try_global::<FakeDaemonReads>().map(|it| it.pages.iter());
    asked
        .into_iter()
        .flatten()
        .map(|(parts, _)| *parts)
        .collect()
}

/// The oldest page read still unanswered.
pub(crate) fn answer_page_for_test(answer: PageAnswer, cx: &mut App) {
    let (_, asked) = cx.default_global::<FakeDaemonReads>().pages.remove(0);
    let _send_stopped = asked.send(answer);
}
