//! The wait for the daemon's answer to one request.

use std::pin::Pin;
use std::task::{Context, Poll, ready};

use tokio::sync::oneshot;

use super::ClientError;
use crate::protocol::requests::Request;
use crate::protocol::{ReplyBody, RequestFailure};

pub(super) type ReplyResult = Result<ReplyBody, RequestFailure>;

/// The request is sent by the time this is returned, so letting go of it takes nothing back.
#[must_use = "an answer may be a failure"]
pub struct Reply<Answer> {
    received: oneshot::Receiver<ReplyResult>,
    answer_in: fn(ReplyBody) -> Option<Answer>,
}

impl<Answer> Reply<Answer> {
    pub(super) fn to<R: Request<Answer = Answer>>(
        received: oneshot::Receiver<ReplyResult>,
    ) -> Reply<Answer> {
        Reply {
            received,
            answer_in: R::answer_in,
        }
    }
}

impl<Answer> Future for Reply<Answer> {
    type Output = Result<Answer, ClientError>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let received = ready!(Pin::new(&mut self.received).poll(context));
        Poll::Ready(match received {
            Ok(Ok(reply)) => (self.answer_in)(reply).ok_or(ClientError::UnexpectedReply),
            Ok(Err(failure)) => Err(ClientError::Refused(failure)),
            Err(_) => Err(ClientError::Disconnected),
        })
    }
}
