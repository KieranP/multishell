//! The helper's socket as the in-process daemon serves it: reports reach their
//! session, window requests reach the app, and a shutdown leaves nothing behind.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use multishell_core::shared::terminal::TerminalSize;
use multishell_daemon::control::{
    ControlRefusal, ControlReply, ControlRequest, ReportedState, SessionStateReport,
};
use multishell_daemon::helper_socket::{SocketFailure, SocketFailureKind, request};
use multishell_daemon::test_support::{launch_in, output_until, report, serving, shell_script_in};
use multishell_daemon::{
    Attachment, DaemonSetup, SessionLaunch, SessionState, SessionUpdate, connect_in_process,
    start_in_process,
};
use multishell_test_support::scratch::{ScratchSocket, scratch_dir, write_script};
use tempfile::TempDir;
use tokio::io::AsyncWriteExt as _;
use tokio::net::UnixStream;
use tokio::time::timeout;
use uuid::Uuid;

const PATIENCE: Duration = Duration::from_secs(10);
/// Wide enough that a scratch path printed before the attach sits on one row
/// of the snapshot.
const COLUMNS: u16 = 400;

fn script_in(home: &Path, pane: Uuid, script: &str) -> SessionLaunch {
    SessionLaunch {
        pane,
        ..widened(shell_script_in(home, script))
    }
}

fn widened(launch: SessionLaunch) -> SessionLaunch {
    let size = TerminalSize {
        columns: COLUMNS,
        ..launch.size
    };
    SessionLaunch { size, ..launch }
}

async fn state_becomes(attachment: &mut Attachment, wanted: Option<SessionState>) {
    timeout(PATIENCE, async {
        while let Some(update) = attachment.updates.recv().await {
            if let SessionUpdate::Changed(summary) = update
                && summary.state == wanted
            {
                return;
            }
        }
        panic!("the session ended before its state became {wanted:?}");
    })
    .await
    .unwrap_or_else(|_| panic!("the state never became {wanted:?}"));
}

async fn helper_request(socket: &Path, request_line: String) -> String {
    let socket = socket.to_owned();
    tokio::task::spawn_blocking(move || request(&request_line, &socket, Some(PATIENCE)).unwrap())
        .await
        .unwrap()
}

#[tokio::test]
async fn a_session_is_told_its_pane_and_where_to_report() {
    let socket = ScratchSocket::new("env");
    let home = scratch_dir("env");
    let client = serving(&socket).await;
    let pane = Uuid::new_v4();
    let printing = "printf '<%s|%s>' \"$MULTISHELL_PANE_ID\" \"$MULTISHELL_SOCKET\"; sleep 5";
    let session = client
        .open_session(script_in(home.path(), pane, printing))
        .await
        .unwrap();
    let mut attachment = client.attach(session).await.unwrap();
    let text = output_until(&mut attachment.updates, ">").await;
    let expected = format!(
        "<{}|{}>",
        multishell_daemon::control::wire_uuid::text(pane),
        socket.path().display()
    );
    assert!(text.contains(&expected), "{text:?}");
}

#[tokio::test]
async fn a_second_daemon_on_a_socket_already_served_still_starts_and_says_who_holds_it() {
    let socket = ScratchSocket::new("twice");
    let _first = serving(&socket).await;
    let setup = DaemonSetup {
        socket: Some(socket.path().to_owned()),
        ..DaemonSetup::default()
    };

    let second = start_in_process(setup).await.unwrap();

    let in_use = SocketFailure {
        kind: SocketFailureKind::InUse,
        path: socket.path().to_owned(),
    };
    assert_eq!(second.socket_failure, Some(in_use));
}

#[tokio::test]
async fn a_second_daemon_leaves_the_links_to_the_helper_of_the_one_serving_the_socket() {
    let state = scratch_dir("links");
    let paths_of = |helper: &str| DaemonSetup {
        socket: Some(state.path().join("s.sock")),
        helper: Some(state.path().join(helper)),
        ..DaemonSetup::default()
    };
    let _first = start_in_process(paths_of("first")).await.unwrap();
    let second = start_in_process(paths_of("second")).await.unwrap();

    assert!(second.socket_failure.is_some());
    let linked: Vec<PathBuf> = std::fs::read_dir(state.path())
        .unwrap()
        .filter_map(|it| std::fs::read_link(it.unwrap().path().join("multishell")).ok())
        .collect();
    assert_eq!(linked, vec![state.path().join("first"); linked.len()]);
    assert!(!linked.is_empty());
}

#[tokio::test]
async fn launch_files_that_cannot_be_written_are_told_and_the_rest_still_start() {
    let state = scratch_dir("launch-files");
    let setup = || DaemonSetup {
        socket: Some(state.path().join("s.sock")),
        helper: Some(state.path().join("helper")),
        integration_folder: Some(state.path().join("integration")),
        ..DaemonSetup::default()
    };
    let whole = start_in_process(setup()).await.unwrap();
    assert!(whole.launch_file_failure.is_none());
    whole.client.shut_down().await.unwrap();
    let mut links: Vec<PathBuf> = std::fs::read_dir(state.path())
        .unwrap()
        .map(|it| it.unwrap().path().join("multishell"))
        .filter(|it| it.is_symlink())
        .collect();
    links.sort();
    let [blocked, kept] = links.as_slice() else {
        panic!("the start made {links:?}");
    };
    for folder in [blocked.parent().unwrap(), &state.path().join("integration")] {
        std::fs::remove_dir_all(folder).unwrap();
        std::fs::write(folder, "in the way").unwrap();
    }
    std::fs::remove_file(kept).unwrap();

    let started = start_in_process(setup()).await.unwrap();

    assert!(started.socket_failure.is_none());
    assert_eq!(started.launch_file_failure.unwrap().path, *blocked);
    assert!(kept.is_symlink());
    started.client.shut_down().await.unwrap();

    std::fs::remove_file(blocked.parent().unwrap()).unwrap();
    let without_scripts = start_in_process(setup()).await.unwrap();
    assert_eq!(
        without_scripts.launch_file_failure.unwrap().path,
        state.path().join("integration")
    );
}

#[tokio::test]
async fn a_helper_of_another_name_is_run_as_multishell_through_the_link_beside_the_socket() {
    let socket = ScratchSocket::new("link");
    let home = scratch_dir("link");
    let helper = write_script(
        "printf 'the helper ran.'",
        &home.path().join("multishell-cli"),
    );
    write_script("printf 'the app ran.'", &home.path().join("Multishell")).unwrap();
    let setup = DaemonSetup {
        socket: Some(socket.path().to_owned()),
        helper: Some(helper.unwrap()),
        ..DaemonSetup::default()
    };
    let client = connect_in_process(setup).await.unwrap();
    let session = client
        .open_session(shell_script_in(
            home.path(),
            "multishell; printf 'done.'; sleep 5",
        ))
        .await
        .unwrap();
    let mut attachment = client.attach(session).await.unwrap();

    let text = output_until(&mut attachment.updates, "done.").await;

    assert!(text.contains("the helper ran."), "{text:?}");
}

#[tokio::test]
async fn a_report_naming_a_sessions_pane_sets_its_state_and_idle_clears_it() {
    let socket = ScratchSocket::new("report");
    let home = scratch_dir("report");
    let client = serving(&socket).await;
    let pane = Uuid::new_v4();
    let session = client
        .open_session(script_in(home.path(), pane, "sleep 10"))
        .await
        .unwrap();
    let mut attachment = client.attach(session).await.unwrap();

    let mut waiting = SessionStateReport::new(ReportedState::Attention);
    waiting.session = Some(pane);
    report(socket.path(), waiting).await;
    state_becomes(&mut attachment, Some(SessionState::Waiting)).await;

    let mut idle = SessionStateReport::new(ReportedState::Idle);
    idle.session = Some(pane);
    report(socket.path(), idle).await;
    state_becomes(&mut attachment, None).await;
}

#[tokio::test]
async fn a_report_naming_another_pane_changes_nothing() {
    let socket = ScratchSocket::new("other");
    let home = scratch_dir("other");
    let client = serving(&socket).await;
    let pane = Uuid::new_v4();
    let session = client
        .open_session(script_in(home.path(), pane, "sleep 10"))
        .await
        .unwrap();
    let mut attachment = client.attach(session).await.unwrap();

    let mut stranger = SessionStateReport::new(ReportedState::Error);
    stranger.session = Some(Uuid::new_v4());
    report(socket.path(), stranger).await;
    let mut ours = SessionStateReport::new(ReportedState::Running);
    ours.session = Some(pane);
    report(socket.path(), ours).await;

    timeout(PATIENCE, async {
        while let Some(update) = attachment.updates.recv().await {
            if let SessionUpdate::Changed(summary) = update {
                assert_ne!(summary.state, Some(SessionState::Failed));
                if summary.state == Some(SessionState::Running) {
                    return;
                }
            }
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn a_window_request_reaches_the_app_and_its_answer_reaches_the_helper() {
    let socket = ScratchSocket::new("window");
    let client = serving(&socket).await;
    let mut requests = client.answer_window_requests().await.unwrap();
    let answering = client.clone();
    tokio::spawn(async move {
        let asked = requests.recv().await.unwrap();
        assert_eq!(
            asked.request,
            ControlRequest::ResizeWindow {
                width: 1280.0,
                height: 800.0
            }
        );
        answering.answer_window_request(asked.ask, ControlReply::output("sized".to_owned()));
    });

    let line = ControlRequest::ResizeWindow {
        width: 1280.0,
        height: 800.0,
    }
    .encoded_line()
    .unwrap();
    let answer = helper_request(socket.path(), line).await;

    assert_eq!(answer, "{\"output\":\"sized\"}\n");
}

#[tokio::test]
async fn a_helper_that_hangs_up_before_its_answer_withdraws_its_window_request() {
    let socket = ScratchSocket::new("withdrawn");
    let client = serving(&socket).await;
    let mut requests = client.answer_window_requests().await.unwrap();
    let mut helper = UnixStream::connect(socket.path()).await.unwrap();
    let line = ControlRequest::Info {}.encoded_line().unwrap();
    helper.write_all(line.as_bytes()).await.unwrap();
    let asked = timeout(PATIENCE, requests.recv()).await.unwrap().unwrap();
    let is_withdrawn = asked.withdrawal_check();
    assert!(!is_withdrawn());

    drop(helper);

    timeout(PATIENCE, asked.withdrawn()).await.unwrap();
    assert!(is_withdrawn());
}

#[tokio::test]
async fn a_window_answer_past_the_frame_limit_reaches_the_helper_whole_and_keeps_the_connection() {
    let socket = ScratchSocket::new("bigwindow");
    let client = serving(&socket).await;
    let mut requests = client.answer_window_requests().await.unwrap();
    let answering = client.clone();
    let screenshot = "A".repeat(17 * 1024 * 1024);
    let answer_text = screenshot.clone();
    tokio::spawn(async move {
        while let Some(asked) = requests.recv().await {
            answering.answer_window_request(asked.ask, ControlReply::output(answer_text.clone()));
        }
    });
    let line = ControlRequest::Screenshot { pane: None }
        .encoded_line()
        .unwrap();

    let first = helper_request(socket.path(), line.clone()).await;
    let second = helper_request(socket.path(), line).await;

    assert_eq!(
        ControlReply::parse(&first),
        Some(ControlReply::output(screenshot))
    );
    assert_eq!(first, second);
    assert!(!client.is_closed());
}

#[tokio::test]
async fn a_window_request_with_no_app_to_answer_it_is_told_there_is_no_window() {
    let socket = ScratchSocket::new("nowindow");
    let _client = serving(&socket).await;

    let answer = helper_request(
        socket.path(),
        ControlRequest::Info {}.encoded_line().unwrap(),
    )
    .await;

    assert_eq!(
        ControlReply::parse(&answer),
        Some(ControlReply::refused(ControlRefusal::NoWindow {}))
    );
}

#[tokio::test]
async fn a_line_that_is_neither_a_report_nor_a_request_gets_no_answer() {
    let socket = ScratchSocket::new("stray");
    let client = serving(&socket).await;
    let _requests = client.answer_window_requests().await.unwrap();

    let answer = helper_request(socket.path(), "hello\n".to_owned()).await;

    assert_eq!(answer, "");
}

/// A stand-in `bash` that prints the `--init-file` the daemon gives it, so
/// the test learns where the integration's folder is.
fn bash_printing_its_init_file(folder: &TempDir) -> PathBuf {
    write_script(
        "printf '<%s>' \"$2\"; sleep 10",
        &folder.path().join("bash"),
    )
    .unwrap()
}

#[tokio::test]
async fn shutting_down_removes_the_socket_and_the_shell_integrations_folder() {
    let socket = ScratchSocket::new("down");
    let home = scratch_dir("down");
    let client = serving(&socket).await;
    let bash = SessionLaunch {
        shell: Some(bash_printing_its_init_file(&home)),
        ..widened(launch_in(home.path()))
    };
    let session = client.open_session(bash).await.unwrap();
    let mut attachment = client.attach(session).await.unwrap();
    let text = output_until(&mut attachment.updates, ">").await;
    let init_file = PathBuf::from(text.split_once('<').unwrap().1.split_once('>').unwrap().0);
    assert!(init_file.is_file(), "{init_file:?}");
    assert!(socket.path().exists());

    timeout(PATIENCE, client.shut_down())
        .await
        .unwrap()
        .unwrap();

    assert!(!socket.path().exists());
    let folder = init_file.parent().unwrap().parent().unwrap();
    assert!(!folder.exists(), "{folder:?}");
    let refused = client
        .open_session(shell_script_in(home.path(), "true"))
        .await;
    assert!(refused.is_err());
}
