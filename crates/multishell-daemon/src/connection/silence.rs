//! An app across ssh that has gone in silence, as a laptop asleep does: its link stays open here for
//! hours, and with it what the app said it was looking at. docs/develop/daemon/remote-hosts.md.

use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

use super::AppPlace;
use crate::protocol::{Frame, FrameError, write_frame};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SilenceLimits {
    pub(super) ping_after: Duration,
    /// From the ping's writing. Long, as the ping waits behind the 2 MB of output ssh may hold:
    /// a link of 17 KB/s passes that on in time.
    pub(super) answer_within: Duration,
}

const ACROSS_SSH: SilenceLimits = SilenceLimits {
    ping_after: Duration::from_secs(30),
    answer_within: Duration::from_secs(120),
};

/// `None` for the app this daemon runs in, which goes with it.
pub(super) fn silence_limits(app: AppPlace) -> Option<SilenceLimits> {
    (app == AppPlace::AcrossSsh).then_some(ACROSS_SSH)
}

type LastHeard = Arc<Mutex<Instant>>;

#[derive(Clone, Copy)]
struct Ping {
    began_at: Instant,
    written_at: Instant,
}

pub(super) struct Silence {
    limits: SilenceLimits,
    last_heard: LastHeard,
    last_ping: Option<Ping>,
}

#[derive(Debug, PartialEq, Eq)]
enum Due {
    Ping,
    HangUp,
    LookAgain(Instant),
}

impl Silence {
    pub(super) fn new(limits: SilenceLimits) -> Silence {
        Silence {
            limits,
            last_heard: Arc::new(Mutex::new(Instant::now())),
            last_ping: None,
        }
    }

    fn due(&self, heard_at: Instant, now: Instant) -> Due {
        let unanswered = self.last_ping.filter(|ping| ping.began_at > heard_at);
        let Some(ping) = unanswered else {
            let ping_at = heard_at + self.limits.ping_after;
            return if now >= ping_at {
                Due::Ping
            } else {
                Due::LookAgain(ping_at)
            };
        };
        let ends_at = ping.written_at + self.limits.answer_within;
        if now >= ends_at {
            Due::HangUp
        } else {
            Due::LookAgain(ends_at.min(now + self.limits.ping_after))
        }
    }

    pub(super) async fn ping(
        &mut self,
        writer: &mut (impl AsyncWrite + Unpin),
    ) -> Result<(), FrameError> {
        let began_at = Instant::now();
        write_frame(writer, &Frame::Ping).await?;
        self.last_ping = Some(Ping {
            began_at,
            written_at: Instant::now(),
        });
        Ok(())
    }
}

/// Resolves as the next ping is due, with a failure once one has gone unanswered too long; never
/// where there is no silence to watch.
pub(super) async fn ping_due(silence: Option<&Silence>) -> Result<(), FrameError> {
    let Some(silence) = silence else {
        return std::future::pending().await;
    };
    loop {
        let heard_at = *lock(&silence.last_heard);
        match silence.due(heard_at, Instant::now()) {
            Due::Ping => return Ok(()),
            Due::HangUp => {
                return Err(FrameError::Io(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "the app answered no ping",
                )));
            }
            Due::LookAgain(at) => tokio::time::sleep_until(at.into()).await,
        }
    }
}

/// Notes each byte that comes and not each frame, as a large one may be minutes on its way.
pub(super) struct HeardReader<R> {
    inner: R,
    last_heard: Option<LastHeard>,
}

impl<R> HeardReader<R> {
    pub(super) fn new(inner: R, silence: Option<&Silence>) -> HeardReader<R> {
        HeardReader {
            inner,
            last_heard: silence.map(|it| Arc::clone(&it.last_heard)),
        }
    }
}

impl<R: AsyncRead + Unpin> AsyncRead for HeardReader<R> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let read = Pin::new(&mut self.inner).poll_read(cx, buffer);
        if let (Poll::Ready(Ok(())), Some(last_heard)) = (&read, &self.last_heard) {
            *lock(last_heard) = Instant::now();
        }
        read
    }
}

fn lock(last_heard: &LastHeard) -> std::sync::MutexGuard<'_, Instant> {
    last_heard.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    fn pinged(heard_at: Instant, writing_took: Duration) -> Silence {
        let began_at = heard_at + ACROSS_SSH.ping_after;
        Silence {
            last_ping: Some(Ping {
                began_at,
                written_at: began_at + writing_took,
            }),
            ..Silence::new(ACROSS_SSH)
        }
    }

    #[test]
    fn an_app_is_pinged_once_quiet_and_only_where_ssh_carries_it() {
        let silence = Silence::new(ACROSS_SSH);
        let heard_at = Instant::now();
        let ping_at = heard_at + ACROSS_SSH.ping_after;

        assert_eq!(silence.due(heard_at, heard_at), Due::LookAgain(ping_at));
        assert_eq!(silence.due(heard_at, ping_at), Due::Ping);
        assert_eq!(silence_limits(AppPlace::ThisProcess), None);
    }

    #[test]
    fn an_unanswered_ping_ends_the_link_however_long_it_took_to_write() {
        let heard_at = Instant::now();
        let writing_took = 10 * ACROSS_SSH.answer_within;
        let silence = pinged(heard_at, writing_took);
        let written_at = heard_at + ACROSS_SSH.ping_after + writing_took;
        let ends_at = written_at + ACROSS_SSH.answer_within;

        assert_eq!(
            silence.due(heard_at, ends_at - SECOND),
            Due::LookAgain(ends_at)
        );
        assert_eq!(silence.due(heard_at, ends_at), Due::HangUp);
    }

    #[test]
    fn anything_heard_since_the_ping_began_answers_it() {
        let heard_at = Instant::now();
        let silence = pinged(heard_at, SECOND);
        let answered_at = heard_at + ACROSS_SSH.ping_after;
        let next_ping_at = answered_at + ACROSS_SSH.ping_after;

        assert_eq!(
            silence.due(answered_at, answered_at + SECOND),
            Due::LookAgain(next_ping_at)
        );
        assert_eq!(silence.due(answered_at, next_ping_at), Due::Ping);
    }

    #[tokio::test]
    async fn part_of_a_frame_counts_as_heard() {
        let silence = Silence::new(ACROSS_SSH);
        let before = *lock(&silence.last_heard);
        let (mut app, daemon_end) = tokio::io::duplex(64);
        let mut reader = HeardReader::new(daemon_end, Some(&silence));
        app.write_all(b"p").await.unwrap();

        reader.read_u8().await.unwrap();

        assert!(*lock(&silence.last_heard) > before);
    }
}
