//! Stands in for the account's own `gh`: a test sees what is asked and answers
//! when it wants to.

use gpui::{App, AsyncApp, Global};
use multishell_services::{
    CheckLog, MachineFolder, PullRequest, PullRequestCheck, PullRequestPageParts,
    PullRequestPageReading, ServiceReadFailure,
};
use tokio::sync::oneshot;

use super::gh_reads;
use crate::hosts::Hosts;

type PageAnswer = Result<PullRequestPageReading, ServiceReadFailure>;

struct AskedLogs {
    page: String,
    check_names: Vec<String>,
    answer: oneshot::Sender<Vec<CheckLog>>,
}

#[derive(Default)]
struct FakeGhReads {
    logs: Vec<AskedLogs>,
    pages: Vec<(PullRequestPageParts, oneshot::Sender<PageAnswer>)>,
}

impl Global for FakeGhReads {}

pub(super) async fn read_check_logs(
    worktree: MachineFolder,
    page: String,
    checks: Vec<PullRequestCheck>,
    cx: &mut AsyncApp,
) -> Vec<CheckLog> {
    if cx.update(|cx| Hosts::are_services_stood_in_for(cx)) {
        return gh_reads::read_check_logs(worktree, page, checks, cx).await;
    }
    let not_answered = vec![CheckLog::Failed(ServiceReadFailure::NotRun); checks.len()];
    let (answer, answered) = oneshot::channel();
    cx.update(|cx| {
        cx.default_global::<FakeGhReads>().logs.push(AskedLogs {
            page,
            check_names: checks.into_iter().map(|it| it.name).collect(),
            answer,
        });
    });
    answered.await.unwrap_or(not_answered)
}

pub(super) async fn read_pull_request_page(
    worktree: MachineFolder,
    pull_request: PullRequest,
    parts: PullRequestPageParts,
    cx: &mut AsyncApp,
) -> PageAnswer {
    if cx.update(|cx| Hosts::are_services_stood_in_for(cx)) {
        let reading = gh_reads::read_pull_request_page(worktree, pull_request, parts, cx);
        return reading.await;
    }
    let (answer, answered) = oneshot::channel();
    cx.update(|cx| {
        let fake = cx.default_global::<FakeGhReads>();
        fake.pages.push((parts, answer));
    });
    answered.await.unwrap_or(Err(ServiceReadFailure::NotRun))
}

/// The page and check names of each read still unanswered.
pub(crate) fn asked_logs_for_test(cx: &App) -> Vec<(String, Vec<String>)> {
    let asked = cx.try_global::<FakeGhReads>().map(|it| it.logs.iter());
    asked
        .into_iter()
        .flatten()
        .map(|it| (it.page.clone(), it.check_names.clone()))
        .collect()
}

/// The oldest read still unanswered.
pub(crate) fn answer_logs_for_test(answer: Vec<CheckLog>, cx: &mut App) {
    let asked = cx.default_global::<FakeGhReads>().logs.remove(0);
    let _send_stopped = asked.answer.send(answer);
}

/// The parts of each page read still unanswered.
pub(crate) fn asked_pages_for_test(cx: &App) -> Vec<PullRequestPageParts> {
    let asked = cx.try_global::<FakeGhReads>().map(|it| it.pages.iter());
    asked
        .into_iter()
        .flatten()
        .map(|(parts, _)| *parts)
        .collect()
}

/// The oldest page read still unanswered.
pub(crate) fn answer_page_for_test(answer: PageAnswer, cx: &mut App) {
    let (_, asked) = cx.default_global::<FakeGhReads>().pages.remove(0);
    let _send_stopped = asked.send(answer);
}
