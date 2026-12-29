use std::os::unix::net::UnixListener;

use tokio::net::UnixStream as AsyncUnixStream;
use uuid::Uuid;

use super::*;
use crate::client::{ClientError, SessionUpdate};
use crate::protocol::{
    FoundSession, Frame, Hello, ReplyBody, RequestFailure, RequestMessage, SessionId,
    SessionLaunch, read_frame, write_frame,
};
use crate::remote_host::INSTALL_FOLDER;
use crate::test_support::{script_in, update_where};

/// Two builds installed side by side, the first with a pane left running as the app moved on to
/// the second.
struct Updated {
    scratch: tempfile::TempDir,
    earlier: Serving,
    current: Serving,
    left_running: SessionLaunch,
    session: SessionId,
}

const ECHOES: &str = "printf 'before\\n'; while read line; do printf 'after:%s\\n' \"$line\"; done";

fn build_in(scratch: &tempfile::TempDir, id: &str) -> PathBuf {
    let folder = scratch.path().join(INSTALL_FOLDER).join(id);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

async fn daemon_of(scratch: &tempfile::TempDir, id: &str, idle_exit: Duration) -> Serving {
    Serving::start_in(short_scratch_dir("host"), build_in(scratch, id), idle_exit).await
}

impl Updated {
    async fn with_a_pane_left_running(earliers_idle_exit: Duration) -> Updated {
        let scratch = short_scratch_dir("host");
        let earlier = daemon_of(&scratch, "00000000000000aa", earliers_idle_exit).await;
        let left_running = script_in(scratch.path(), Uuid::new_v4(), ECHOES);
        let app = earlier.client().await;
        let session = app.open_session(left_running.clone()).await.unwrap();
        drop(app);
        let current = daemon_of(&scratch, "00000000000000bb", LONG_IDLE).await;
        Updated {
            scratch,
            earlier,
            current,
            left_running,
            session,
        }
    }

    /// As opened by the pane, which starts its program where none runs.
    fn launch(&self, script: &str) -> SessionLaunch {
        script_in(self.scratch.path(), self.left_running.pane, script)
    }
}

async fn exit_heard(updates: &mut tokio::sync::mpsc::Receiver<SessionUpdate>) {
    update_where(updates, "an exit", |update| {
        matches!(update, SessionUpdate::Exited(_)).then_some(())
    })
    .await;
}

#[tokio::test]
async fn a_pane_opened_after_an_update_finds_the_shell_the_earlier_build_runs() {
    let updated = Updated::with_a_pane_left_running(LONG_IDLE).await;
    let app = updated.current.client().await;

    let (session, mut attachment) =
        open_and_attach(&app, updated.launch("printf 'started again'; sleep 30")).await;
    output_until(&mut attachment.updates, "before").await;
    app.send_input(session, b"typed\r".to_vec()).unwrap();
    output_until(&mut attachment.updates, "after:typed").await;
    let wider = crate::test_support::terminal_size(100, 30);
    app.resize(session, wider).await.unwrap();
    assert_eq!(app.attach(session).await.unwrap().size, wider);
}

#[tokio::test]
async fn an_app_whose_connection_dropped_reattaches_to_a_shell_of_the_earlier_build() {
    let updated = Updated::with_a_pane_left_running(LONG_IDLE).await;
    let before = updated.current.client().await;
    before
        .open_session(updated.left_running.clone())
        .await
        .unwrap();
    drop(before);

    let app = updated.current.client().await;
    let wider = crate::test_support::terminal_size(100, 30);
    app.resize(updated.session, wider).await.unwrap();
    let mut attachment = app.attach(updated.session).await.unwrap();

    assert_eq!(attachment.size, wider);
    output_until(&mut attachment.updates, "before").await;
}

#[tokio::test]
async fn closing_a_pane_ends_its_shell_in_the_earlier_build_though_it_was_never_opened_since() {
    let updated = Updated::with_a_pane_left_running(Duration::from_millis(200)).await;
    let app = updated.current.client().await;

    app.close_pane(updated.left_running.pane).await.unwrap();

    let ended = timeout(PATIENCE, updated.earlier.served).await;
    assert!(matches!(ended, Ok(Ok(Ok(())))), "{ended:?}");
}

#[tokio::test]
async fn the_earlier_builds_daemon_ends_once_its_last_pane_closes_with_the_app_still_connected() {
    let updated = Updated::with_a_pane_left_running(Duration::from_millis(200)).await;
    let app = updated.current.client().await;
    let (session, _attachment) = open_and_attach(&app, updated.left_running.clone()).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!updated.earlier.served.is_finished());

    app.close_session(session).await.unwrap();

    let ended = timeout(PATIENCE, updated.earlier.served).await;
    assert!(matches!(ended, Ok(Ok(Ok(())))), "{ended:?}");
    assert!(!app.is_closed());
}

#[tokio::test]
async fn a_pane_whose_shell_ended_in_the_earlier_build_starts_afresh_in_this_one() {
    let updated = Updated::with_a_pane_left_running(LONG_IDLE).await;
    let app = updated.earlier.client().await;
    let mut attachment = app.attach(updated.session).await.unwrap();
    app.send_input(updated.session, vec![4]).unwrap();
    exit_heard(&mut attachment.updates).await;

    let app = updated.current.client().await;
    let (_, mut attachment) =
        open_and_attach(&app, updated.launch("printf 'started again'; sleep 30")).await;
    output_until(&mut attachment.updates, "started again").await;
}

async fn next_request(daemon_end: &mut AsyncUnixStream) -> RequestMessage {
    match read_frame(daemon_end).await.unwrap() {
        Some(Frame::Request(request)) => request,
        other => panic!("asked {other:?}"),
    }
}

/// Another build's daemon for the test to speak, listening from the start.
struct FakeEarlierDaemon {
    scratch: tempfile::TempDir,
    listener: tokio::net::UnixListener,
}

impl FakeEarlierDaemon {
    fn start() -> FakeEarlierDaemon {
        let scratch = short_scratch_dir("host");
        let folder = build_in(&scratch, "00000000000000aa");
        let listener = UnixListener::bind(daemon_socket_in(&folder)).unwrap();
        listener.set_nonblocking(true).unwrap();
        FakeEarlierDaemon {
            scratch,
            listener: tokio::net::UnixListener::from_std(listener).unwrap(),
        }
    }

    async fn greeted(&self, hello: Hello) -> AsyncUnixStream {
        let (mut stream, _) = timeout(PATIENCE, self.listener.accept())
            .await
            .unwrap()
            .unwrap();
        read_frame(&mut stream).await.unwrap();
        write_frame(&mut stream, &Frame::Hello(hello))
            .await
            .unwrap();
        stream
    }
}

#[tokio::test]
async fn an_earlier_builds_daemon_that_dies_ends_its_panes_and_answers_what_was_asked_of_them() {
    let fake = FakeEarlierDaemon::start();
    let current = daemon_of(&fake.scratch, "00000000000000bb", LONG_IDLE).await;
    let app = current.client().await;
    let launch = shell_script_in(fake.scratch.path(), "sleep 30");
    let (pane, session) = (launch.pane, SessionId(7));
    let opening = tokio::spawn(app.open_session(launch));
    let mut daemon_end = fake.greeted(Hello::ours()).await;
    let asked = next_request(&mut daemon_end).await;
    let found = ReplyBody::SessionFound(Some(FoundSession { session, pane }));
    write_frame(&mut daemon_end, &Frame::reply(asked.id, Ok(found)))
        .await
        .unwrap();
    assert_eq!(opening.await.unwrap().unwrap(), session);
    let attaching = app.clone();
    let attaching = tokio::spawn(async move { attaching.attach(session).await });
    let asked = next_request(&mut daemon_end).await;
    let size = crate::test_support::terminal_size(80, 24);
    let attached = Frame::reply(asked.id, Ok(ReplyBody::Attached(size)));
    write_frame(&mut daemon_end, &attached).await.unwrap();
    let mut attachment = attaching.await.unwrap().unwrap();
    let clearing = tokio::spawn(app.clear_state(session));
    next_request(&mut daemon_end).await;

    drop(daemon_end);

    let cleared = timeout(PATIENCE, clearing).await.unwrap().unwrap();
    assert!(matches!(
        cleared,
        Err(ClientError::Refused(RequestFailure::NoSuchSession(ended))) if ended == session
    ));
    exit_heard(&mut attachment.updates).await;
}

#[tokio::test]
async fn an_earlier_build_that_speaks_of_sessions_otherwise_leaves_the_pane_to_start_afresh() {
    let fake = FakeEarlierDaemon::start();
    let current = daemon_of(&fake.scratch, "00000000000000bb", LONG_IDLE).await;
    let app = current.client().await;
    let launch = shell_script_in(fake.scratch.path(), "printf 'afresh'; sleep 30");
    let pane = launch.pane;
    let opening = tokio::spawn(app.open_session(launch));
    let stranger = Hello {
        protocol: Hello::ours().protocol + 1,
        session_protocol: Hello::ours().session_protocol + 1,
        ..Hello::ours()
    };
    let _daemon_end = fake.greeted(stranger).await;

    let session = opening.await.unwrap().unwrap();

    let mut attachment = app.attach(session).await.unwrap();
    output_until(&mut attachment.updates, "afresh").await;
    assert!(app.close_pane(pane).await.is_ok());
}

#[tokio::test]
async fn an_earlier_builds_daemon_that_answers_nothing_holds_up_no_pane_for_long_and_is_owed_closes()
 {
    let fake = FakeEarlierDaemon::start();
    let current = daemon_of(&fake.scratch, "00000000000000bb", LONG_IDLE).await;
    let app = current.client().await;
    let panes = [0; 5].map(|_| shell_script_in(fake.scratch.path(), "sleep 30"));
    let pane = panes[0].pane;

    let opened = panes.map(|launch| tokio::spawn(app.open_session(launch)));
    for opening in opened {
        let opened = timeout(PATIENCE / 2, opening).await.unwrap().unwrap();
        assert!(opened.is_ok());
    }

    assert!(matches!(
        app.close_pane(pane).await,
        Err(ClientError::Refused(RequestFailure::OtherBuildSilent))
    ));
}
