//! The daemon's side of one connection, over any byte stream: the in-process
//! duplex locally, ssh's pipes remotely.

use std::sync::atomic::{AtomicU64, Ordering};

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;

use crate::client::{Client, ClientError};
use crate::daemon::{Daemon, DaemonSetup};
use crate::git_watch::GitWatchHandle;
use crate::protocol::{
    Frame, FrameError, HandshakeError, Hello, ReplyBody, ReplyMessage, RequestBody, RequestMessage,
    read_frame, write_frame,
};
use crate::sessions::SessionCommand;
use crate::worktree_requests;

/// Frames queued for one connection before a session waits for it to drain.
const OUTGOING_FRAMES: usize = 256;
/// The in-process duplex's buffer each way.
const IN_PROCESS_BUFFER: usize = 256 * 1024;

/// Tells one connection's subscriptions from another's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ConnectionId(u64);

#[derive(Debug, thiserror::Error)]
pub(crate) enum ConnectionError {
    #[error(transparent)]
    Frame(#[from] FrameError),
    #[error(transparent)]
    Handshake(#[from] HandshakeError),
    #[error("a client sent a frame only a daemon sends")]
    UnexpectedFrame,
}

/// Starts this host's daemon inside the calling process and connects to it
/// over an in-memory duplex, so the local path speaks the wire format too.
pub async fn connect_in_process(setup: DaemonSetup) -> Result<Client, ClientError> {
    let daemon = Daemon::start(&setup).map_err(ClientError::DaemonDidNotStart)?;
    let (app_end, daemon_end) = tokio::io::duplex(IN_PROCESS_BUFFER);
    tokio::spawn(async move {
        if let Err(error) = serve(daemon_end, daemon).await {
            eprintln!("multishell: the in-process daemon's connection ended: {error}");
        }
    });
    Client::connect(app_end).await
}

/// Answers one client until it disconnects, then detaches it from every session.
pub(crate) async fn serve<S>(stream: S, daemon: Daemon) -> Result<(), ConnectionError>
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    static NEXT_CONNECTION: AtomicU64 = AtomicU64::new(1);
    let connection = ConnectionId(NEXT_CONNECTION.fetch_add(1, Ordering::Relaxed));
    let (mut reader, mut writer) = tokio::io::split(stream);
    let Some(Frame::Hello(hello)) = read_frame(&mut reader).await? else {
        return Err(HandshakeError::NoHello.into());
    };
    write_frame(&mut writer, &Frame::Hello(Hello::ours())).await?;
    hello.check()?;

    let (outgoing, mut queued) = mpsc::channel::<Frame>(OUTGOING_FRAMES);
    let writing = tokio::spawn(async move {
        while let Some(frame) = queued.recv().await {
            write_frame(&mut writer, &frame).await?;
        }
        Ok::<(), FrameError>(())
    });
    let read = answer_frames(&mut reader, &daemon, connection, &outgoing).await;
    daemon.sessions.detach_everywhere(connection);
    daemon.window_requests.forget(connection);
    drop(outgoing);
    writing.abort();
    read
}

async fn answer_frames(
    reader: &mut (impl AsyncRead + Unpin),
    daemon: &Daemon,
    connection: ConnectionId,
    outgoing: &mpsc::Sender<Frame>,
) -> Result<(), ConnectionError> {
    // Dropped as the connection ends, which ends the watch.
    let mut git_watch = None;
    while let Some(frame) = read_frame(reader).await? {
        match frame {
            Frame::Request(request) => {
                answer(request, daemon, connection, outgoing, &mut git_watch).await;
            }
            Frame::Input { session, bytes } => {
                let _closed_meanwhile = daemon.sessions.send(session, SessionCommand::Input(bytes));
            }
            Frame::Hello(_)
            | Frame::Reply(_)
            | Frame::Event(_)
            | Frame::Output { .. }
            | Frame::Snapshot { .. } => return Err(ConnectionError::UnexpectedFrame),
        }
    }
    Ok(())
}

async fn answer(
    request: RequestMessage,
    daemon: &Daemon,
    connection: ConnectionId,
    outgoing: &mpsc::Sender<Frame>,
    git_watch: &mut Option<GitWatchHandle>,
) {
    if let Some(answering) = worktree_requests::answer_later(&request.body, &daemon.operations) {
        let outgoing = outgoing.clone();
        tokio::spawn(async move {
            let reply = Frame::Reply(ReplyMessage {
                id: request.id,
                result: answering.await,
            });
            let _client_gone = outgoing.send(reply).await;
        });
        return;
    }
    let body = request.body;
    let sessions = &daemon.sessions;
    let result = match body {
        RequestBody::OpenSession(launch) => sessions
            .open(launch, daemon.socket_path())
            .await
            .map(|session| ReplyBody::SessionOpened { session }),
        RequestBody::Attach { session } => {
            let attach = SessionCommand::Attach {
                connection,
                request: request.id,
                frames: outgoing.clone(),
            };
            match sessions.send(session, attach) {
                // The session replies itself, ahead of its snapshot.
                Ok(()) => return,
                Err(failure) => Err(failure),
            }
        }
        RequestBody::Detach { session } => sessions
            .send(session, SessionCommand::Detach { connection })
            .map(|()| ReplyBody::Done),
        RequestBody::Resize { session, size } => sessions
            .send(session, SessionCommand::Resize(size))
            .map(|()| ReplyBody::Done),
        RequestBody::SetSeen { session, is_seen } => sessions
            .send(
                session,
                SessionCommand::SetSeen {
                    connection,
                    is_seen,
                },
            )
            .map(|()| ReplyBody::Done),
        RequestBody::ClearState { session } => sessions
            .send(session, SessionCommand::ClearState)
            .map(|()| ReplyBody::Done),
        // A session that ended on its own is as closed as the client asked.
        RequestBody::CloseSession { session } => {
            let _ended_already = sessions.send(session, SessionCommand::Close);
            Ok(ReplyBody::Done)
        }
        RequestBody::AnswerWindowRequests => {
            daemon
                .window_requests
                .add_answerer(connection, outgoing.clone());
            Ok(ReplyBody::Done)
        }
        RequestBody::WindowReply { ask, reply } => {
            daemon.window_requests.answer(ask, reply);
            Ok(ReplyBody::Done)
        }
        RequestBody::ShutDown => {
            daemon.shut_down().await;
            Ok(ReplyBody::Done)
        }
        RequestBody::StopOperation { operation } => {
            daemon.operations.stop(operation);
            Ok(ReplyBody::Done)
        }
        RequestBody::WatchGit(order) => {
            git_watch
                .get_or_insert_with(|| GitWatchHandle::start(outgoing.clone()))
                .order(order);
            Ok(ReplyBody::Done)
        }
        RequestBody::ReadStatus { worktree } => match git_watch {
            Some(watch) => {
                let reading = watch.read_status(worktree);
                let outgoing = outgoing.clone();
                tokio::spawn(async move {
                    let status = reading.await.ok().flatten();
                    let reply = Frame::Reply(ReplyMessage {
                        id: request.id,
                        result: Ok(ReplyBody::Status(status)),
                    });
                    let _client_gone = outgoing.send(reply).await;
                });
                return;
            }
            None => Ok(ReplyBody::Status(None)),
        },
        RequestBody::FolderKind { .. }
        | RequestBody::ListWorktrees { .. }
        | RequestBody::AddWorktree { .. }
        | RequestBody::BlockingBranch { .. }
        | RequestBody::RemovalFacts { .. }
        | RequestBody::RemoveWorktree(_)
        | RequestBody::RemoveBranch(_)
        | RequestBody::RunHook { .. } => unreachable!("answered later above"),
    };
    let reply = Frame::Reply(ReplyMessage {
        id: request.id,
        result,
    });
    let _client_gone = outgoing.send(reply).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_daemon_answers_a_hello_of_another_protocol_with_its_own_and_hangs_up() {
        let (mut client_end, daemon_end) = tokio::io::duplex(4096);
        let daemon = Daemon::start(&DaemonSetup::default()).unwrap();
        let serving = tokio::spawn(serve(daemon_end, daemon));
        let stranger = Hello {
            protocol: Hello::ours().protocol + 1,
            version: "0.0.0".to_owned(),
        };
        write_frame(&mut client_end, &Frame::Hello(stranger))
            .await
            .unwrap();
        assert_eq!(
            read_frame(&mut client_end).await.unwrap(),
            Some(Frame::Hello(Hello::ours()))
        );
        assert!(matches!(
            serving.await.unwrap(),
            Err(ConnectionError::Handshake(
                HandshakeError::VersionMismatch { .. }
            ))
        ));
    }

    #[tokio::test]
    async fn a_client_whose_first_frame_is_not_a_hello_is_refused() {
        let (mut client_end, daemon_end) = tokio::io::duplex(4096);
        let daemon = Daemon::start(&DaemonSetup::default()).unwrap();
        let serving = tokio::spawn(serve(daemon_end, daemon));
        let input = Frame::Input {
            session: crate::protocol::SessionId(1),
            bytes: b"x".to_vec(),
        };
        write_frame(&mut client_end, &input).await.unwrap();
        assert!(matches!(
            serving.await.unwrap(),
            Err(ConnectionError::Handshake(HandshakeError::NoHello))
        ));
    }

    #[tokio::test]
    async fn a_client_refuses_a_daemon_of_another_protocol() {
        let (client_end, mut daemon_end) = tokio::io::duplex(4096);
        let connecting = tokio::spawn(Client::connect(client_end));
        assert!(matches!(
            read_frame(&mut daemon_end).await.unwrap(),
            Some(Frame::Hello(_))
        ));
        let stranger = Hello {
            protocol: Hello::ours().protocol + 1,
            version: "0.0.0".to_owned(),
        };
        write_frame(&mut daemon_end, &Frame::Hello(stranger))
            .await
            .unwrap();
        assert!(matches!(
            connecting.await.unwrap(),
            Err(ClientError::Handshake(
                HandshakeError::VersionMismatch { .. }
            ))
        ));
    }
}
