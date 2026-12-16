//! The daemon's side of one connection, over any byte stream: the in-process
//! duplex locally, ssh's pipes remotely.

mod stall_limit;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;

use crate::agent_requests;
use crate::client::{Client, ClientError};
use crate::daemon::{Daemon, DaemonSetup};
use crate::drops_directory::answer_write_note;
use crate::file_requests;
use crate::git_watch::GitWatchHandle;
use crate::helper_socket::SocketFailure;
use crate::process_log::log_error;
use crate::protocol::{
    Frame, FrameError, HandshakeError, Hello, ReplyBody, ReplyMessage, RequestBody, RequestFailure,
    RequestId, RequestMessage, read_frame, write_frame,
};
use crate::services::ServiceStandIn;
use crate::sessions::SessionCommand;
use crate::terminal_snapshot;
use crate::tool_requests;
use crate::work_recording::Recording;
use crate::worktree_requests;
pub(crate) use stall_limit::StallLimited;

/// Frames queued for one connection before a session waits for it to drain. One holds up to
/// 64 KB of output, and all of it is still drawn after a Ctrl-C.
const OUTGOING_FRAMES: usize = 8;
/// The in-process duplex's buffer each way.
const IN_PROCESS_BUFFER: usize = 256 * 1024;

/// Tells one connection's subscriptions from another's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ConnectionId(u64);

impl ConnectionId {
    pub(crate) fn next() -> Self {
        static NEXT_CONNECTION: AtomicU64 = AtomicU64::new(1);
        Self(NEXT_CONNECTION.fetch_add(1, Ordering::Relaxed))
    }
}

/// Where the app at the other end runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AppPlace {
    ThisProcess,
    AcrossSsh,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum ConnectionError {
    #[error(transparent)]
    Frame(#[from] FrameError),
    #[error(transparent)]
    Handshake(#[from] HandshakeError),
    #[error("a client sent a frame only a daemon sends")]
    UnexpectedFrame,
}

/// This machine's daemon, running inside the app.
pub struct InProcessDaemon {
    pub client: Client,
    /// Why the helper's socket is not served, where it was asked for and is not.
    pub socket_failure: Option<SocketFailure>,
}

/// As `start_in_process`, for a caller that asked for no socket or needs none.
pub async fn connect_in_process(setup: DaemonSetup) -> Result<Client, ClientError> {
    Ok(start_in_process(setup).await?.client)
}

/// Starts this host's daemon inside the calling process and connects to it
/// over an in-memory duplex, so the local path speaks the wire format too.
pub async fn start_in_process(setup: DaemonSetup) -> Result<InProcessDaemon, ClientError> {
    let (daemon, socket_failure) = Daemon::start(&setup).map_err(ClientError::DaemonDidNotStart)?;
    let (app_end, daemon_end) = tokio::io::duplex(IN_PROCESS_BUFFER);
    tokio::spawn(async move {
        if let Err(error) = serve(daemon_end, daemon, AppPlace::ThisProcess).await {
            log_error("serving the app from this process", &error);
        }
    });
    Ok(InProcessDaemon {
        client: Client::connect(app_end).await?,
        socket_failure,
    })
}

/// Answers one client until it disconnects, then detaches it from every session.
pub(crate) async fn serve<S>(
    stream: S,
    daemon: Daemon,
    app: AppPlace,
) -> Result<(), ConnectionError>
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let connection = ConnectionId::next();
    let (mut reader, mut writer) = tokio::io::split(stream);
    let Some(Frame::Hello(hello)) = read_frame(&mut reader).await? else {
        return Err(HandshakeError::NoHello.into());
    };
    write_frame(&mut writer, &Frame::Hello(Hello::ours())).await?;
    hello.check()?;

    let (outgoing, mut queued) = mpsc::channel::<Frame>(OUTGOING_FRAMES);
    let mut writing = tokio::spawn(async move {
        while let Some(frame) = queued.recv().await {
            let frame = packed_for(app, frame).await;
            match write_frame(&mut writer, &frame).await {
                Err(FrameError::Unencodable(error)) => {
                    log_error("encoding a frame for the app", &error);
                    if let Some(failure) = failure_in_place_of(&frame, &error) {
                        write_frame(&mut writer, &failure).await?;
                    }
                }
                written => written?,
            }
        }
        Ok::<(), FrameError>(())
    });
    // A writer that gave up ends the connection, as a peer taking nothing is gone.
    let read = tokio::select! {
        read = answer_frames(&mut reader, &daemon, connection, &outgoing) => read,
        written = &mut writing => match written {
            Ok(Err(error)) => Err(error.into()),
            _ => Ok(()),
        },
    };
    daemon.sessions.detach_everywhere(connection);
    daemon.window_requests.forget(connection);
    drop(outgoing);
    writing.abort();
    read
}

/// Here and not on the sessions' thread, where every other session would wait.
async fn packed_for(app: AppPlace, frame: Frame) -> Frame {
    match frame {
        Frame::Snapshot { session, bytes } if app == AppPlace::AcrossSsh => Frame::Snapshot {
            session,
            bytes: terminal_snapshot::compressed(bytes).await,
        },
        frame => frame,
    }
}

/// A reply that would not encode still answers its request, as a failure, and
/// an empty snapshot still tells the app there is none to wait for.
fn failure_in_place_of(frame: &Frame, error: &serde_json::Error) -> Option<Frame> {
    match frame {
        Frame::Reply(reply) => Some(Frame::Reply(ReplyMessage {
            id: reply.id,
            result: Err(RequestFailure::Unencodable(error.to_string())),
        })),
        Frame::Snapshot { session, .. } => Some(Frame::Snapshot {
            session: *session,
            bytes: Vec::new(),
        }),
        _ => None,
    }
}

/// Dropped as the connection ends, which ends the watch and the recording, and
/// clears the stand-in as the app is launched again.
#[derive(Default)]
struct OwnedByConnection {
    git_watch: Option<GitWatchHandle>,
    stand_in: Option<Arc<ServiceStandIn>>,
    debug_recording: Option<Recording>,
}

async fn answer_frames(
    reader: &mut (impl AsyncRead + Unpin),
    daemon: &Daemon,
    connection: ConnectionId,
    outgoing: &mpsc::Sender<Frame>,
) -> Result<(), ConnectionError> {
    let mut own = OwnedByConnection::default();
    while let Some(frame) = read_frame(reader).await? {
        match frame {
            Frame::Request(request) => {
                answer(request, daemon, connection, outgoing, &mut own).await;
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
    own: &mut OwnedByConnection,
) {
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
        RequestBody::SetColors { session, colors } => sessions
            .send(session, SessionCommand::SetColors(colors))
            .map(|()| ReplyBody::Done),
        RequestBody::SetRules { session, rules } => sessions
            .send(session, SessionCommand::SetRules(rules))
            .map(|()| ReplyBody::Done),
        RequestBody::ClearState { session } => sessions
            .send(session, SessionCommand::ClearState)
            .map(|()| ReplyBody::Done),
        RequestBody::ClearScreen { session } => sessions
            .send(session, SessionCommand::ClearScreen)
            .map(|()| ReplyBody::Done),
        RequestBody::ResetScreen { session } => sessions
            .send(session, SessionCommand::ResetScreen)
            .map(|()| ReplyBody::Done),
        RequestBody::SetSeenWorktree { worktree } => {
            sessions.set_seen_worktree(connection, worktree);
            Ok(ReplyBody::Done)
        }
        RequestBody::ClearWorktreeState { worktree } => {
            sessions.clear_worktree_state(worktree);
            Ok(ReplyBody::Done)
        }
        RequestBody::Report(report) => {
            sessions.report(&report);
            Ok(ReplyBody::Done)
        }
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
            sessions
                .watch_worktrees(connection, outgoing.clone(), &order)
                .await;
            own.git_watch
                .get_or_insert_with(|| {
                    GitWatchHandle::start(
                        outgoing.clone(),
                        daemon.service_watch_setup(own.stand_in.clone()),
                        daemon.debug_counters.clone(),
                    )
                })
                .order(order);
            Ok(ReplyBody::Done)
        }
        RequestBody::ReadStatus { worktree } => match &own.git_watch {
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
        RequestBody::ReadBranches { project } => match &own.git_watch {
            Some(watch) => {
                let reading = watch.read_branches(project);
                let outgoing = outgoing.clone();
                tokio::spawn(async move {
                    let _watch_ended = reading.await;
                    let reply = Frame::Reply(ReplyMessage {
                        id: request.id,
                        result: Ok(ReplyBody::Done),
                    });
                    let _client_gone = outgoing.send(reply).await;
                });
                return;
            }
            None => Ok(ReplyBody::Done),
        },
        RequestBody::StandInServices(asked) => {
            own.stand_in = asked.map(|it| Arc::new(*it));
            let reading = own
                .git_watch
                .as_ref()
                .map(|it| it.stand_in_services(own.stand_in.clone()));
            let answering = async move {
                if let Some(reading) = reading {
                    let _watch_ended = reading.await;
                }
                Ok(ReplyBody::Done)
            };
            reply_once_answered(request.id, answering, outgoing);
            return;
        }
        RequestBody::ReadDebugCounts => {
            let sessions = sessions.clone();
            let counters = daemon.debug_counters.clone();
            let work = own
                .debug_recording
                .get_or_insert_with(Recording::start)
                .take();
            let answering =
                async move { Ok(ReplyBody::DebugCounts(counters.read(&sessions, work).await)) };
            reply_once_answered(request.id, answering, outgoing);
            return;
        }
        RequestBody::EndDebugCounts => {
            own.debug_recording = None;
            Ok(ReplyBody::Done)
        }
        RequestBody::WriteNote { name, text } => {
            let drops = daemon.drops_directory.clone();
            let answering = answer_write_note(drops, name, text);
            reply_once_answered(request.id, answering, outgoing);
            return;
        }
        later @ (RequestBody::FolderKind { .. }
        | RequestBody::HasFolder { .. }
        | RequestBody::ListWorktrees { .. }
        | RequestBody::AddWorktree { .. }
        | RequestBody::Fetch { .. }
        | RequestBody::CheckBaseUpdate(_)
        | RequestBody::FetchBase { .. }
        | RequestBody::UpdateFromBase(_)
        | RequestBody::ReadUnfinishedUpdate { .. }
        | RequestBody::ReadUpdateConflicts { .. }
        | RequestBody::AbortUpdate(_)
        | RequestBody::CheckBranchPush(_)
        | RequestBody::PushBranch(_)
        | RequestBody::BlockingBranch { .. }
        | RequestBody::NewWorktreeBranches { .. }
        | RequestBody::RemovalFacts { .. }
        | RequestBody::JudgeRemoval { .. }
        | RequestBody::RemoveWorktree(_)
        | RequestBody::RemoveBranch(_)
        | RequestBody::RunHook { .. }
        | RequestBody::PlaceFiles { .. }
        | RequestBody::ReadSharedSettings { .. }
        | RequestBody::WriteSharedSettings { .. }
        | RequestBody::FindAgents
        | RequestBody::FindEditors
        | RequestBody::RunEditor(_)
        | RequestBody::FindShells
        | RequestBody::AskLoginShellAgain
        | RequestBody::ReadServiceTools
        | RequestBody::FindWebPage { .. }
        | RequestBody::ReadMergeOptions { .. }
        | RequestBody::ReadPullRequestPage { .. }
        | RequestBody::ReadCheckLogs { .. }
        | RequestBody::WriteToPullRequest { .. }
        | RequestBody::AutoRename { .. }
        | RequestBody::ListFiles { .. }
        | RequestBody::ReadFolder { .. }
        | RequestBody::SearchText { .. }
        | RequestBody::OpenFile { .. }
        | RequestBody::OpenLink { .. }
        | RequestBody::ReadFile { .. }
        | RequestBody::IsFileGone { .. }
        | RequestBody::ReadPageImage { .. }
        | RequestBody::ReadAgentHooks
        | RequestBody::ChangeAgentHooks { .. }) => {
            let once_done: Box<dyn FnOnce() + Send> = match (&later, &own.git_watch) {
                (RequestBody::Fetch { project }, Some(watch)) => {
                    Box::new(watch.fetch_noter(project.clone()))
                }
                (RequestBody::AskLoginShellAgain, Some(watch)) => {
                    Box::new(watch.login_shell_noter())
                }
                _ => Box::new(|| {}),
            };
            reply_later(
                request.id,
                &later,
                daemon,
                own.stand_in.as_ref(),
                outgoing,
                once_done,
            );
            return;
        }
    };
    let reply = Frame::Reply(ReplyMessage {
        id: request.id,
        result,
    });
    let _client_gone = outgoing.send(reply).await;
}

fn reply_later(
    id: RequestId,
    body: &RequestBody,
    daemon: &Daemon,
    stand_in: Option<&Arc<ServiceStandIn>>,
    outgoing: &mpsc::Sender<Frame>,
    once_done: impl FnOnce() + Send + 'static,
) {
    let operations = &daemon.operations;
    let answering = worktree_requests::answer_later(body, operations)
        .or_else(|| agent_requests::answer_later(body, operations))
        .or_else(|| tool_requests::answer_later(body, daemon, stand_in))
        .or_else(|| file_requests::answer_later(body, operations));
    let answering = async move {
        let result = match answering {
            Some(answering) => answering.await,
            None => Err(RequestFailure::Unanswerable),
        };
        if result.is_ok() {
            once_done();
        }
        result
    };
    reply_once_answered(id, answering, outgoing);
}

fn reply_once_answered(
    id: RequestId,
    answering: impl Future<Output = Result<ReplyBody, RequestFailure>> + Send + 'static,
    outgoing: &mpsc::Sender<Frame>,
) {
    let outgoing = outgoing.clone();
    tokio::spawn(async move {
        let result = answering.await;
        let _client_gone = outgoing
            .send(Frame::Reply(ReplyMessage { id, result }))
            .await;
    });
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::protocol::TerminalRules;

    #[tokio::test]
    async fn the_daemon_answers_a_hello_of_another_protocol_with_its_own_and_hangs_up() {
        let (mut client_end, daemon_end) = tokio::io::duplex(4096);
        let (daemon, _) = Daemon::start(&DaemonSetup::default()).unwrap();
        let serving = tokio::spawn(serve(daemon_end, daemon, AppPlace::ThisProcess));
        let stranger = Hello {
            protocol: Hello::ours().protocol + 1,
            version: "0.0.0".to_owned(),
            home: None,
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
    async fn a_later_request_no_handler_takes_is_answered_with_a_failure() {
        let (daemon, _) = Daemon::start(&DaemonSetup::default()).unwrap();
        let (outgoing, mut sent) = mpsc::channel(4);

        reply_later(
            RequestId(9),
            &RequestBody::ShutDown,
            &daemon,
            None,
            &outgoing,
            || {},
        );
        drop(outgoing);

        let reply = tokio::time::timeout(Duration::from_secs(5), sent.recv())
            .await
            .unwrap();
        assert!(
            matches!(
                reply,
                Some(Frame::Reply(ReplyMessage {
                    id: RequestId(9),
                    result: Err(RequestFailure::Unanswerable),
                }))
            ),
            "{reply:?}"
        );
    }

    #[test]
    fn a_reply_that_will_not_encode_is_answered_as_a_failure_and_nothing_else_is() {
        let error = serde_json::from_str::<u8>("x").unwrap_err();
        let reply = Frame::Reply(ReplyMessage {
            id: crate::protocol::RequestId(4),
            result: Ok(ReplyBody::Done),
        });
        assert!(matches!(
            failure_in_place_of(&reply, &error),
            Some(Frame::Reply(ReplyMessage {
                id: crate::protocol::RequestId(4),
                result: Err(RequestFailure::Unencodable(_)),
            }))
        ));
        let output = Frame::Output {
            session: crate::protocol::SessionId(1),
            bytes: Vec::new(),
        };
        assert_eq!(failure_in_place_of(&output, &error), None);
    }

    #[tokio::test]
    async fn a_client_whose_first_frame_is_not_a_hello_is_refused() {
        let (mut client_end, daemon_end) = tokio::io::duplex(4096);
        let (daemon, _) = Daemon::start(&DaemonSetup::default()).unwrap();
        let serving = tokio::spawn(serve(daemon_end, daemon, AppPlace::ThisProcess));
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

    async fn served(daemon: &Daemon, stall_limit: Duration) -> Client {
        let (app_end, daemon_end) = tokio::io::duplex(IN_PROCESS_BUFFER);
        tokio::spawn(serve(
            StallLimited::new(daemon_end, stall_limit),
            daemon.clone(),
            AppPlace::ThisProcess,
        ));
        Client::connect(app_end).await.unwrap()
    }

    #[tokio::test]
    async fn only_a_snapshot_bound_for_another_machine_is_compressed() {
        let snapshot = |bytes| Frame::Snapshot {
            session: crate::protocol::SessionId(1),
            bytes,
        };
        let frame = snapshot(b"GHOSTSNP".repeat(100));
        assert_eq!(
            packed_for(AppPlace::ThisProcess, frame.clone()).await,
            frame
        );
        let Frame::Snapshot { bytes, .. } = packed_for(AppPlace::AcrossSsh, frame.clone()).await
        else {
            panic!("a snapshot became another frame");
        };
        assert!(bytes.len() < 800);
        assert_eq!(snapshot(terminal_snapshot::expanded(bytes).await), frame);
    }

    #[tokio::test]
    async fn a_connection_that_stops_reading_lets_go_of_its_session_for_another() {
        let (daemon, _) = Daemon::start(&DaemonSetup::default()).unwrap();
        let stalled = served(&daemon, Duration::from_millis(300)).await;
        let home = tempfile::tempdir().unwrap();
        let launch = crate::protocol::SessionLaunch {
            pane: uuid::Uuid::new_v4(),
            command: Some(crate::protocol::LaunchCommand {
                program: "/bin/sh".into(),
                arguments: vec!["-c".to_owned(), r#"yes "$(printf '\033[H')""#.to_owned()],
            }),
            tab_command: None,
            action_script: None,
            shell: None,
            directory: home.path().to_owned(),
            size: crate::protocol::TerminalSize {
                columns: 80,
                rows: 24,
                cell_width: 8,
                cell_height: 16,
            },
            environment: vec![("HISTFILE".to_owned(), String::new())],
            agent: None,
            colors: None,
            rules: TerminalRules::default(),
        };
        let session = stalled.open_session(launch).await.unwrap();
        let never_read = stalled.attach(session).await.unwrap();
        while never_read.updates.capacity() > 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        // Cursor moves parse fast, so the flood fills the duplex and the queue behind.
        tokio::time::sleep(Duration::from_millis(500)).await;

        let other = served(&daemon, Duration::from_secs(60)).await;
        let attached = tokio::time::timeout(Duration::from_secs(10), async {
            let mut attachment = other.attach(session).await.unwrap();
            while !matches!(
                attachment.updates.recv().await,
                Some(crate::client::SessionUpdate::Output(_))
            ) {}
        })
        .await;

        assert!(attached.is_ok(), "the stalled connection held the session");
        other.close_session(session).await.unwrap();
    }

    #[tokio::test]
    async fn a_session_one_app_closes_is_seen_to_exit_by_another_app_attached_to_it() {
        let (daemon, _) = Daemon::start(&DaemonSetup::default()).unwrap();
        let closing = served(&daemon, Duration::from_secs(60)).await;
        let watching = served(&daemon, Duration::from_secs(60)).await;
        let home = tempfile::tempdir().unwrap();
        let launch = crate::protocol::SessionLaunch {
            pane: uuid::Uuid::new_v4(),
            command: Some(crate::protocol::LaunchCommand {
                program: "/bin/sh".into(),
                arguments: vec!["-c".to_owned(), "read line".to_owned()],
            }),
            tab_command: None,
            action_script: None,
            shell: None,
            directory: home.path().to_owned(),
            size: crate::protocol::TerminalSize {
                columns: 80,
                rows: 24,
                cell_width: 8,
                cell_height: 16,
            },
            environment: vec![("HISTFILE".to_owned(), String::new())],
            agent: None,
            colors: None,
            rules: TerminalRules::default(),
        };
        let session = closing.open_session(launch).await.unwrap();
        let _closers = closing.attach(session).await.unwrap();
        let mut watched = watching.attach(session).await.unwrap();

        closing.close_session(session).await.unwrap();

        let exited = tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                match watched.updates.recv().await {
                    Some(crate::client::SessionUpdate::Exited(_)) => return true,
                    Some(_) => {}
                    None => return false,
                }
            }
        })
        .await;
        assert_eq!(exited, Ok(true));
    }

    #[tokio::test]
    async fn a_clipboard_read_is_put_ahead_of_its_output_to_the_one_app_looking() {
        use crate::client::{Attachment, SessionUpdate};

        async fn heard_until_asked(attachment: &mut Attachment) -> Vec<bool> {
            let mut requests = Vec::new();
            tokio::time::timeout(Duration::from_secs(10), async {
                loop {
                    match attachment.updates.recv().await.unwrap() {
                        SessionUpdate::ClipboardRequested(request) => {
                            requests.push(request.reads_contents);
                        }
                        update
                            if update
                                .text_for_tests()
                                .is_some_and(|it| it.contains("asked")) =>
                        {
                            return requests;
                        }
                        _ => {}
                    }
                }
            })
            .await
            .unwrap()
        }

        let (daemon, _) = Daemon::start(&DaemonSetup::default()).unwrap();
        let looking = served(&daemon, Duration::from_secs(60)).await;
        let other = served(&daemon, Duration::from_secs(60)).await;
        let home = tempfile::tempdir().unwrap();
        let launch = crate::protocol::SessionLaunch {
            pane: uuid::Uuid::new_v4(),
            command: Some(crate::protocol::LaunchCommand {
                program: "/bin/sh".into(),
                arguments: vec![
                    "-c".to_owned(),
                    r"stty -echo; read go; printf '\033]52;c;?\007asked'; read line".to_owned(),
                ],
            }),
            tab_command: None,
            action_script: None,
            shell: None,
            directory: home.path().to_owned(),
            size: crate::protocol::TerminalSize {
                columns: 80,
                rows: 24,
                cell_width: 8,
                cell_height: 16,
            },
            environment: vec![("HISTFILE".to_owned(), String::new())],
            agent: None,
            colors: None,
            rules: TerminalRules::default(),
        };
        let session = looking.open_session(launch).await.unwrap();
        let mut lookers = looking.attach(session).await.unwrap();
        let mut others = other.attach(session).await.unwrap();
        looking.set_seen(session, true).await.unwrap();

        looking.send_input(session, b"go\n".to_vec()).unwrap();

        assert_eq!(heard_until_asked(&mut lookers).await, [true]);
        assert!(heard_until_asked(&mut others).await.is_empty());
        looking.close_session(session).await.unwrap();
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
            home: None,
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
