//! Carrying out what a client asks: instructions in turn, and every other request answered off the
//! read loop.

use tokio::io::AsyncRead;
use tokio::sync::mpsc;

use super::{ConnectionError, ConnectionId};
use crate::daemon::Daemon;
use crate::drops_directory::write_asked_note;
use crate::git_watch::GitWatchHandle;
use crate::other_builds::SessionsElsewhere;
use crate::protocol::requests::{Attach, FindSession, Instruction, Request};
use crate::protocol::{Frame, RequestBody, RequestFailure, RequestId, RequestMessage, read_frame};
use crate::request_answers::text_search::searching;
use crate::request_answers::{Answering, agents, answering, files, tools, worktrees};
use crate::sessions::SessionCommand;
use crate::work_recording::Recording;

/// Dropped as the connection ends, which ends the watch and the recording.
struct OwnedByConnection {
    elsewhere: SessionsElsewhere,
    git_watch: Option<GitWatchHandle>,
    debug_recording: Option<Recording>,
}

pub(super) async fn answer_frames(
    reader: &mut (impl AsyncRead + Unpin),
    daemon: &Daemon,
    connection: ConnectionId,
    outgoing: &mpsc::Sender<Frame>,
    elsewhere: SessionsElsewhere,
) -> Result<(), ConnectionError> {
    let mut own = OwnedByConnection {
        elsewhere,
        git_watch: None,
        debug_recording: None,
    };
    let sessions = &daemon.sessions;
    while let Some(frame) = read_frame(reader).await? {
        let is_ours = |session| sessions.has(session);
        let Some(frame) = own.elsewhere.pass_on(frame, is_ours).await else {
            continue;
        };
        match frame {
            Frame::Request(request) => {
                answer(request, daemon, connection, outgoing, &mut own).await;
            }
            Frame::Input { session, bytes } => {
                let _closed_meanwhile = sessions.send(session, SessionCommand::Input(bytes));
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
        RequestBody::Instruction(closing @ Instruction::ClosePane { pane }) => {
            let closed_here = follow(closing, daemon, connection, outgoing, own).await;
            let elsewhere = own.elsewhere.clone();
            Box::pin(async move {
                closed_here?;
                elsewhere.close_pane(pane).await.map(Instruction::reply)
            })
        }
        RequestBody::Instruction(instruction) => {
            let followed = follow(instruction, daemon, connection, outgoing, own).await;
            let result = followed.map(Instruction::reply);
            let _client_gone = outgoing.send(Frame::reply(id, result)).await;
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
                let _client_gone = outgoing.send(Frame::reply(id, result)).await;
            }
            return;
        }
        RequestBody::OpenSession(launch) => answering(launch, |launch| {
            let (sessions, socket) = (daemon.sessions.clone(), daemon.socket_path());
            let elsewhere = own.elsewhere.clone();
            async move {
                let pane = launch.pane;
                if sessions.find(FindSession::RunningIn(pane)).is_none()
                    && let Some(running) = elsewhere.running_in(pane).await
                {
                    return Ok(running);
                }
                sessions.open(launch, socket).await
            }
        }),
        RequestBody::FindSession(sought) => answering(sought, |sought| {
            let found = daemon.sessions.find(sought);
            async move { Ok(found) }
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
        RequestBody::Worktree(request) => worktrees::answer(request, &daemon.operations, watch),
        RequestBody::Agent(request) => agents::answer(request, &daemon.operations),
        RequestBody::Tool(request) => tools::answer(request, daemon, watch),
        RequestBody::File(request) => files::answer(request, watch),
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
        let _client_gone = outgoing.send(Frame::reply(id, result)).await;
    });
}
