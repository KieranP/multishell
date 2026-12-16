//! Stands in for the daemon, which would run the account's own `gh`: a test sees
//! each question and write, and answers it when it wants to.

use gpui::{App, AsyncApp, Global};
use multishell_core::model::project::ProjectId;
use multishell_daemon::{
    Client, ClientError, MergeOptions, PullRequestWrite, PullRequestWriteEnd, ServiceReadFailure,
};
use tokio::sync::oneshot;

type OptionsAnswer = Result<MergeOptions, ServiceReadFailure>;
type WriteAnswer = Result<PullRequestWriteEnd, ClientError>;

#[derive(Default)]
struct FakeDaemonCalls {
    options: Vec<(String, oneshot::Sender<OptionsAnswer>)>,
    writes: Vec<(String, PullRequestWrite)>,
    write_answers: Vec<oneshot::Sender<WriteAnswer>>,
}

impl Global for FakeDaemonCalls {}

pub(super) async fn read_options(
    _: Option<Client>,
    _: ProjectId,
    page: String,
    _: u64,
    cx: &mut AsyncApp,
) -> OptionsAnswer {
    let (answer, answered) = oneshot::channel();
    cx.update(|cx| {
        cx.default_global::<FakeDaemonCalls>()
            .options
            .push((page, answer));
    });
    answered.await.unwrap_or(Err(ServiceReadFailure::NotRun))
}

pub(super) async fn send_write(
    _: Option<Client>,
    _: ProjectId,
    page: String,
    write: PullRequestWrite,
    cx: &mut AsyncApp,
) -> WriteAnswer {
    let (answer, answered) = oneshot::channel();
    cx.update(|cx| {
        let calls = cx.default_global::<FakeDaemonCalls>();
        calls.writes.push((page, write));
        calls.write_answers.push(answer);
    });
    answered.await.unwrap_or(Err(ClientError::Disconnected))
}

/// The oldest question still unanswered.
pub(crate) fn answer_options_for_test(answer: OptionsAnswer, cx: &mut App) {
    let (_, asked) = cx.default_global::<FakeDaemonCalls>().options.remove(0);
    let _form_gone = asked.send(answer);
}

/// Every write ever sent, answered or not.
pub(crate) fn writes_for_test(cx: &App) -> Vec<(String, PullRequestWrite)> {
    cx.try_global::<FakeDaemonCalls>()
        .map(|it| it.writes.clone())
        .unwrap_or_default()
}

/// The oldest write still unanswered.
pub(crate) fn answer_write_for_test(answer: WriteAnswer, cx: &mut App) {
    let asked = cx
        .default_global::<FakeDaemonCalls>()
        .write_answers
        .remove(0);
    let _app_gone = asked.send(answer);
}
