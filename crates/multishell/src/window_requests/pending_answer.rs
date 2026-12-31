//! The one answer a helper's request is owed. See docs/develop/helper.md.

use gpui::{App, AsyncApp};
use multishell_daemon::control::{ControlRefusal, ControlReply};
use multishell_daemon::{Client, WindowAsk};

use crate::app::log_error;

/// Refuses where it is dropped unanswered, as a closed window drops what waited on it, so no
/// helper is left waiting.
#[must_use]
pub(super) struct PendingAnswer {
    ask: WindowAsk,
    client: Client,
    refusal_if_dropped: ControlRefusal,
    is_answered: bool,
}

impl PendingAnswer {
    pub(super) fn new(ask: WindowAsk, client: Client) -> PendingAnswer {
        PendingAnswer {
            ask,
            client,
            refusal_if_dropped: ControlRefusal::NoWindow {},
            is_answered: false,
        }
    }

    pub(super) fn refusing_if_dropped(mut self, refusal: ControlRefusal) -> PendingAnswer {
        self.refusal_if_dropped = refusal;
        self
    }

    pub(super) fn answer(mut self, reply: ControlReply) {
        self.send(reply);
    }

    pub(super) fn refuse(self, refusal: ControlRefusal) {
        self.answer(ControlReply::refused(refusal));
    }

    /// Answers with what `work` ends in. Dropped before that, it refuses.
    pub(super) fn answer_with<R>(
        self,
        cx: &App,
        work: impl AsyncFnOnce(&mut AsyncApp) -> Result<R, ControlRefusal> + 'static,
    ) where
        Result<R, ControlRefusal>: Into<ControlReply>,
    {
        cx.spawn(async move |cx| {
            let answered = work(cx).await;
            self.answer(answered.into());
        })
        .detach();
    }

    fn send(&mut self, reply: ControlReply) {
        self.is_answered = true;
        self.client.answer_window_request(self.ask, reply);
    }
}

impl Drop for PendingAnswer {
    fn drop(&mut self) {
        if !self.is_answered {
            let refusal = self.refusal_if_dropped.clone();
            log_error(
                "a helper's request was dropped unanswered",
                &format!("{refusal:?}"),
            );
            self.send(ControlReply::refused(refusal));
        }
    }
}
