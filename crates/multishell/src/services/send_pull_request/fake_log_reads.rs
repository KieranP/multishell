//! Stands in for the daemon, which would run the account's own `gh`: a test sees
//! the checks asked about and answers when it wants to.

use gpui::{App, AsyncApp, Global};
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::{CheckLog, Client, ClientError, PullRequestCheck};
use tokio::sync::oneshot;

type LogsAnswer = Result<Vec<CheckLog>, ClientError>;

struct AskedLogs {
    page: String,
    check_names: Vec<String>,
    answer: oneshot::Sender<LogsAnswer>,
}

#[derive(Default)]
struct FakeLogReads(Vec<AskedLogs>);

impl Global for FakeLogReads {}

pub(super) async fn read_check_logs(
    _: Option<Client>,
    _: WorktreeId,
    page: String,
    checks: Vec<PullRequestCheck>,
    cx: &mut AsyncApp,
) -> LogsAnswer {
    let (answer, answered) = oneshot::channel();
    cx.update(|cx| {
        cx.default_global::<FakeLogReads>().0.push(AskedLogs {
            page,
            check_names: checks.into_iter().map(|it| it.name).collect(),
            answer,
        });
    });
    answered.await.unwrap_or(Err(ClientError::Disconnected))
}

/// The page and check names of each read still unanswered.
pub(crate) fn asked_logs_for_test(cx: &App) -> Vec<(String, Vec<String>)> {
    let asked = cx.try_global::<FakeLogReads>().map(|it| it.0.iter());
    asked
        .into_iter()
        .flatten()
        .map(|it| (it.page.clone(), it.check_names.clone()))
        .collect()
}

/// The oldest read still unanswered.
pub(crate) fn answer_logs_for_test(answer: LogsAnswer, cx: &mut App) {
    let asked = cx.default_global::<FakeLogReads>().0.remove(0);
    let _send_stopped = asked.answer.send(answer);
}
