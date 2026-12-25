//! The daemon's side of one connection, over any byte stream: the in-process
//! duplex locally, ssh's pipes remotely.

mod silence;
mod stall_limit;

use std::sync::atomic::{AtomicU64, Ordering};

use multishell_core::process_log::log_error;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;

use crate::agent_requests;
use crate::client::{Client, ClientError};
use crate::daemon::{Daemon, DaemonSetup, LaunchFileFailure};
use crate::drops_directory::write_asked_note;
use crate::file_requests;
use crate::git_watch::GitWatchHandle;
use crate::helper_socket::SocketFailure;
use crate::protocol::requests::{Attach, Instruction, Request};
use crate::protocol::{
    Frame, FrameError, HandshakeError, Hello, ReplyMessage, RequestBody, RequestFailure, RequestId,
    RequestMessage, read_frame, write_compressed_frame, write_frame,
};
use crate::request_answers::{Answering, answering};
use crate::sessions::SessionCommand;
use crate::terminal_snapshot;
use crate::text_search_request::searching;
use crate::tool_requests;
use crate::work_recording::Recording;
use crate::worktree_requests;
use silence::{HeardReader, Silence, SilenceLimits, ping_due, silence_limits};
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
    pub launch_file_failure: Option<LaunchFileFailure>,
}

/// As `start_in_process`, for a caller that asked for no socket or needs none.
pub async fn connect_in_process(setup: DaemonSetup) -> Result<Client, ClientError> {
    Ok(start_in_process(setup).await?.client)
}

/// Starts this host's daemon inside the calling process and connects to it
/// over an in-memory duplex, so the local path speaks the wire format too.
pub async fn start_in_process(setup: DaemonSetup) -> Result<InProcessDaemon, ClientError> {
    let (daemon, failures) = Daemon::start(&setup).map_err(ClientError::DaemonDidNotStart)?;
    let (app_end, daemon_end) = tokio::io::duplex(IN_PROCESS_BUFFER);
    tokio::spawn(async move {
        if let Err(error) = serve(daemon_end, daemon, AppPlace::ThisProcess).await {
            log_error("serving the app from this process", &error);
        }
    });
    Ok(InProcessDaemon {
        client: Client::connect(app_end).await?,
        socket_failure: failures.socket,
        launch_file_failure: failures.launch_file,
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
    serve_within(silence_limits(app), stream, daemon, app).await
}

async fn serve_within<S>(
    limits: Option<SilenceLimits>,
    stream: S,
    daemon: Daemon,
    app: AppPlace,
) -> Result<(), ConnectionError>
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let connection = ConnectionId::next();
    let (reader, mut writer) = tokio::io::split(stream);
    let mut silence = limits.map(Silence::new);
    let mut reader = HeardReader::new(reader, silence.as_ref());
    let Some(Frame::Hello(hello)) = read_frame(&mut reader).await? else {
        return Err(HandshakeError::NoHello.into());
    };
    write_frame(&mut writer, &Frame::Hello(Hello::ours())).await?;
    hello.check()?;

    let (outgoing, mut queued) = mpsc::channel::<Frame>(OUTGOING_FRAMES);
    let mut writing = tokio::spawn(async move {
        loop {
            let frame = tokio::select! {
                frame = queued.recv() => match frame {
                    Some(frame) => trimmed_for(app, frame).await,
                    None => return Ok::<(), FrameError>(()),
                },
                due = ping_due(silence.as_ref()) => {
                    due?;
                    if let Some(silence) = &mut silence {
                        silence.ping(&mut writer).await?;
                    }
                    continue;
                }
            };
            match write_for(app, &mut writer, &frame).await {
                Err(FrameError::Unencodable(error)) => {
                    log_error("encoding a frame for the app", &error);
                    if let Some(failure) = failure_in_place_of(&frame, &error) {
                        write_frame(&mut writer, &failure).await?;
                    }
                }
                written => written?,
            }
        }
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

async fn write_for(
    app: AppPlace,
    writer: &mut (impl AsyncWrite + Unpin),
    frame: &Frame,
) -> Result<(), FrameError> {
    match app {
        AppPlace::ThisProcess => write_frame(writer, frame).await,
        AppPlace::AcrossSsh => write_compressed_frame(writer, frame).await,
    }
}

/// Here and not on the sessions' thread, where every other session would wait.
async fn trimmed_for(app: AppPlace, frame: Frame) -> Frame {
    match frame {
        Frame::Snapshot { session, bytes } if app == AppPlace::AcrossSsh => Frame::Snapshot {
            session,
            bytes: terminal_snapshot::with_fewer_pixels(bytes).await,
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

/// Dropped as the connection ends, which ends the watch and the recording.
#[derive(Default)]
struct OwnedByConnection {
    git_watch: Option<GitWatchHandle>,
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
            // Heard as it was read, which is all it is for.
            Frame::Pong => {}
            Frame::Hello(_)
            | Frame::Ping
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
    let id = request.id;
    let watch = own.git_watch.as_ref();
    let answer = match request.body {
        RequestBody::Instruction(instruction) => {
            let followed = follow(instruction, daemon, connection, outgoing, own).await;
            let result = followed.map(Instruction::reply);
            let _client_gone = outgoing
                .send(Frame::Reply(ReplyMessage { id, result }))
                .await;
            return;
        }
        RequestBody::Attach(Attach { session }) => {
            let attach = SessionCommand::Attach {
                connection,
                request: id,
                frames: outgoing.clone(),
            };
            // The session replies itself, ahead of its snapshot.
            if let Err(failure) = daemon.sessions.send(session, attach) {
                let result = Err(failure);
                let _client_gone = outgoing
                    .send(Frame::Reply(ReplyMessage { id, result }))
                    .await;
            }
            return;
        }
        RequestBody::OpenSession(launch) => answering(launch, |launch| {
            let (sessions, socket) = (daemon.sessions.clone(), daemon.socket_path());
            async move { sessions.open(launch, socket).await }
        }),
        RequestBody::ReadStatus(asked) => answering(asked, |asked| {
            let reading = watch.map(|watch| watch.read_status(asked.worktree));
            async move {
                Ok(match reading {
                    Some(reading) => reading.await.ok().flatten(),
                    None => None,
                })
            }
        }),
        RequestBody::ReadBranches(asked) => answering(asked, |asked| {
            let reading = watch.map(|watch| watch.read_branches(asked.project));
            async move {
                if let Some(reading) = reading {
                    let _watch_ended = reading.await;
                }
                Ok(())
            }
        }),
        RequestBody::ReadDebugCounts(asked) => {
            let recording = own.debug_recording.get_or_insert_with(Recording::start);
            answering(asked, |_| {
                let work = recording.take();
                let (sessions, counters) = (daemon.sessions.clone(), daemon.debug_counters.clone());
                async move { Ok(counters.read(&sessions, work).await) }
            })
        }
        RequestBody::WriteNote(note) => answering(note, |note| {
            write_asked_note(daemon.drops_directory.clone(), note)
        }),
        RequestBody::SearchText(search) => answering(search, |search| {
            searching(id, search, &daemon.operations, outgoing)
        }),
        RequestBody::Worktree(request) => {
            worktree_requests::answer(request, &daemon.operations, watch)
        }
        RequestBody::Agent(request) => agent_requests::answer(request, &daemon.operations),
        RequestBody::Tool(request) => tool_requests::answer(request, daemon, watch),
        RequestBody::File(request) => file_requests::answer(request),
    };
    reply_once_answered(id, answer, outgoing);
}

/// Done before the connection's next frame is read, so what follows finds it so.
async fn follow(
    instruction: Instruction,
    daemon: &Daemon,
    connection: ConnectionId,
    outgoing: &mpsc::Sender<Frame>,
    own: &mut OwnedByConnection,
) -> Result<(), RequestFailure> {
    let sessions = &daemon.sessions;
    match instruction {
        Instruction::Resize { session, size } => {
            return sessions.send(session, SessionCommand::Resize(size));
        }
        Instruction::SetSeen { session, is_seen } => {
            let seen = SessionCommand::SetSeen {
                connection,
                is_seen,
            };
            return sessions.send(session, seen);
        }
        Instruction::SetVisible {
            session,
            is_visible,
        } => {
            let visible = SessionCommand::SetVisible {
                connection,
                is_visible,
            };
            return sessions.send(session, visible);
        }
        Instruction::SetColors { session, colors } => {
            return sessions.send(session, SessionCommand::SetColors(colors));
        }
        Instruction::SetRules { session, rules } => {
            return sessions.send(session, SessionCommand::SetRules(rules));
        }
        Instruction::ClearState { session } => {
            return sessions.send(session, SessionCommand::ClearState);
        }
        Instruction::ClearScreen { session } => {
            return sessions.send(session, SessionCommand::ClearScreen);
        }
        Instruction::ResetScreen { session } => {
            return sessions.send(session, SessionCommand::ResetScreen);
        }
        Instruction::SetSeenWorktree { worktree } => {
            sessions.set_seen_worktree(connection, worktree);
        }
        Instruction::ClearWorktreeState { worktree } => sessions.clear_worktree_state(worktree),
        Instruction::Report(report) => sessions.report(&report),
        // A session that ended on its own is as closed as the client asked.
        Instruction::CloseSession { session } => {
            let _ended_already = sessions.send(session, SessionCommand::Close);
        }
        Instruction::ClosePane { pane } => sessions.close_pane(pane),
        Instruction::AnswerWindowRequests => {
            let answerer = outgoing.clone();
            daemon.window_requests.add_answerer(connection, answerer);
        }
        Instruction::WindowReply { ask, reply } => daemon.window_requests.answer(ask, reply),
        Instruction::ShutDown => daemon.shut_down().await,
        Instruction::StopOperation { operation } => daemon.operations.stop(operation),
        Instruction::WatchGit(order) => {
            sessions.watch_worktrees(connection, outgoing.clone(), &order);
            own.git_watch
                .get_or_insert_with(|| {
                    GitWatchHandle::start(outgoing.clone(), daemon.debug_counters.clone())
                })
                .order(order);
        }
        Instruction::EndDebugCounts => own.debug_recording = None,
    }
    Ok(())
}

fn reply_once_answered(id: RequestId, answering: Answering, outgoing: &mpsc::Sender<Frame>) {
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

    use multishell_test_support::wait::poll_until_async;

    use super::*;
    use crate::protocol::ReplyBody;
    use crate::test_support::shell_script_in;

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
    async fn only_what_is_bound_for_another_machine_is_compressed() {
        let session = crate::protocol::SessionId(1);
        let bytes = b"GHOSTSNP".repeat(1000);
        let output = Frame::Output {
            session,
            bytes: bytes.clone(),
        };
        for frame in [output, Frame::Snapshot { session, bytes }] {
            let (mut here, mut there) = (Vec::new(), Vec::new());
            write_for(AppPlace::ThisProcess, &mut here, &frame)
                .await
                .unwrap();
            write_for(AppPlace::AcrossSsh, &mut there, &frame)
                .await
                .unwrap();
            assert_eq!(here, frame.encode().unwrap());
            assert!(there.len() < 800);
            assert_eq!(
                read_frame(&mut there.as_slice()).await.unwrap(),
                Some(frame)
            );
        }
    }

    #[tokio::test]
    async fn a_connection_that_stops_reading_lets_go_of_its_session_for_another() {
        let (daemon, _) = Daemon::start(&DaemonSetup::default()).unwrap();
        let stalled = served(&daemon, Duration::from_millis(300)).await;
        let home = tempfile::tempdir().unwrap();
        let launch = shell_script_in(home.path(), r#"yes "$(printf '\033[H')""#);
        let session = stalled.open_session(launch).await.unwrap();
        let never_read = stalled.attach(session).await.unwrap();
        let is_full = || never_read.updates.capacity() == 0;
        assert!(poll_until_async(PATIENCE, is_full).await);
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
        let launch = shell_script_in(home.path(), "read line");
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
        let script = r"stty -echo; read go; printf '\033]52;c;?\007asked'; read line";
        let launch = shell_script_in(home.path(), script);
        let session = looking.open_session(launch).await.unwrap();
        let mut lookers = looking.attach(session).await.unwrap();
        let mut others = other.attach(session).await.unwrap();
        looking.set_seen(session, true).await.unwrap();

        looking.send_input(session, b"go\n".to_vec()).unwrap();

        assert_eq!(heard_until_asked(&mut lookers).await, [true]);
        assert!(heard_until_asked(&mut others).await.is_empty());
        looking.close_session(session).await.unwrap();
    }

    const SHORT_SILENCE: SilenceLimits = SilenceLimits {
        ping_after: Duration::from_millis(100),
        answer_within: Duration::from_millis(400),
    };
    const PATIENCE: Duration = Duration::from_secs(10);

    #[tokio::test]
    async fn an_app_that_answers_no_ping_loses_its_claim_to_be_looking_at_a_pane() {
        let (daemon, _) = Daemon::start(&DaemonSetup::default()).unwrap();
        let other = served(&daemon, PATIENCE).await;
        let home = tempfile::tempdir().unwrap();
        let launch = shell_script_in(home.path(), "read line");
        let pane = launch.pane;
        let session = other.open_session(launch).await.unwrap();
        let mut attachment = other.attach(session).await.unwrap();
        let (mut silent_app, daemon_end) = tokio::io::duplex(IN_PROCESS_BUFFER);
        let serving = tokio::spawn(serve_within(
            Some(SHORT_SILENCE),
            daemon_end,
            daemon.clone(),
            AppPlace::AcrossSsh,
        ));
        let looking = Frame::Request(RequestMessage {
            id: RequestId(1),
            body: Instruction::SetSeen {
                session,
                is_seen: true,
            }
            .into(),
        });
        for frame in [Frame::Hello(Hello::ours()), looking] {
            write_frame(&mut silent_app, &frame).await.unwrap();
        }

        let served = tokio::time::timeout(PATIENCE, serving).await;
        assert!(
            matches!(served, Ok(Ok(Err(_)))),
            "the silent app is still served: {served:?}"
        );
        let mut done = crate::control::SessionStateReport::new(crate::control::ReportedState::Done);
        done.session = Some(pane);
        other.report(done).await.unwrap();
        let landed = tokio::time::timeout(PATIENCE, async {
            while let Some(update) = attachment.updates.recv().await {
                if let crate::client::SessionUpdate::Changed(summary) = update
                    && summary.state == Some(crate::protocol::SessionState::Done)
                {
                    return true;
                }
            }
            false
        })
        .await;

        assert_eq!(landed, Ok(true));
        other.close_session(session).await.unwrap();
    }

    #[tokio::test]
    async fn an_idle_app_stays_connected_by_answering_pings() {
        let (daemon, _) = Daemon::start(&DaemonSetup::default()).unwrap();
        let (app_end, daemon_end) = tokio::io::duplex(IN_PROCESS_BUFFER);
        tokio::spawn(serve_within(
            Some(SHORT_SILENCE),
            daemon_end,
            daemon,
            AppPlace::AcrossSsh,
        ));
        let idle = Client::connect(app_end).await.unwrap();

        let hung_up = tokio::time::timeout(SHORT_SILENCE.answer_within * 4, idle.closed()).await;

        assert!(hung_up.is_err(), "an app that answers was hung up on");
    }

    const STALL: Duration = Duration::from_secs(3);

    fn is_folder_with_one_stalled(folder: &std::path::Path) -> bool {
        if folder.ends_with("stalled") {
            std::thread::sleep(STALL);
        }
        folder.is_dir()
    }

    #[tokio::test]
    async fn a_pane_opened_in_a_folder_that_does_not_answer_holds_up_no_other_request() {
        let (mut daemon, _) = Daemon::start(&DaemonSetup::default()).unwrap();
        daemon.sessions = daemon
            .sessions
            .asking_of_folders_with(is_folder_with_one_stalled);
        let app = served(&daemon, PATIENCE).await;
        let home = tempfile::tempdir().unwrap();
        let stalled = shell_script_in(&home.path().join("stalled"), "read line");
        let opening = tokio::spawn({
            let app = app.clone();
            async move { app.open_session(stalled).await }
        });
        tokio::time::sleep(Duration::from_millis(100)).await;

        let opened = tokio::time::timeout(
            STALL / 2,
            app.open_session(shell_script_in(home.path(), "read line")),
        )
        .await;

        assert!(opened.is_ok(), "one folder held up the other's pane");
        assert!(opening.await.unwrap().is_ok());
        daemon.sessions.shut_down().await;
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
