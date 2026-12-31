//! Stands in for the account's own `gh`: a test sees each question and write, and
//! answers it when it wants to.

use gpui::{App, AsyncApp, Global};
use multishell_services::{
    MachineFolder, MergeOptions, PullRequestWrite, PullRequestWriteEnd, ServiceReadFailure,
};
use tokio::sync::oneshot;

type OptionsAnswer = Result<MergeOptions, ServiceReadFailure>;

#[derive(Default)]
struct FakeGhCalls {
    options: Vec<(String, oneshot::Sender<OptionsAnswer>)>,
    writes: Vec<(String, PullRequestWrite)>,
    write_answers: Vec<oneshot::Sender<PullRequestWriteEnd>>,
}

impl Global for FakeGhCalls {}

pub(super) async fn read_options(
    _: MachineFolder,
    pull_request_url: String,
    cx: &mut AsyncApp,
) -> OptionsAnswer {
    let (answer, answered) = oneshot::channel();
    cx.update(|cx| {
        cx.default_global::<FakeGhCalls>()
            .options
            .push((pull_request_url, answer));
    });
    answered.await.unwrap_or(Err(ServiceReadFailure::NotRun))
}

pub(super) async fn send_write(
    _: MachineFolder,
    pull_request_url: String,
    write: PullRequestWrite,
    cx: &mut AsyncApp,
) -> PullRequestWriteEnd {
    let (answer, answered) = oneshot::channel();
    cx.update(|cx| {
        let calls = cx.default_global::<FakeGhCalls>();
        calls.writes.push((pull_request_url, write));
        calls.write_answers.push(answer);
    });
    answered
        .await
        .unwrap_or(PullRequestWriteEnd::NotSent(ServiceReadFailure::NotRun))
}

/// The oldest question still unanswered.
pub(crate) fn answer_options_for_test(answer: OptionsAnswer, cx: &mut App) {
    let (_, asked) = cx.default_global::<FakeGhCalls>().options.remove(0);
    let _form_gone = asked.send(answer);
}

/// Every write ever sent, answered or not.
pub(crate) fn writes_for_test(cx: &App) -> Vec<(String, PullRequestWrite)> {
    cx.try_global::<FakeGhCalls>()
        .map(|it| it.writes.clone())
        .unwrap_or_default()
}

/// The oldest write still unanswered.
pub(crate) fn answer_write_for_test(answer: PullRequestWriteEnd, cx: &mut App) {
    let asked = cx.default_global::<FakeGhCalls>().write_answers.remove(0);
    let _app_gone = asked.send(answer);
}
