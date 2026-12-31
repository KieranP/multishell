mod other_builds;

use multishell_test_support::scratch::short_scratch_dir;
use multishell_test_support::wait::poll_until_async;
use tokio::time::timeout;

use super::*;
use crate::client::Client;
use crate::control::ControlReply;
use crate::helper_socket::folder_of_length;
use crate::running_copy::{BroughtForward, bring_running_copy_forward};
use crate::test_support::{open_and_attach, output_until, shell_script_in};

const PATIENCE: Duration = Duration::from_secs(10);
const LONG_IDLE: Duration = Duration::from_secs(600);

/// As `serve_host` sets it up, less the login shell, which a test never starts.
fn setup_for(folder: &BuildFolder, account: &StatePaths) -> DaemonSetup {
    DaemonSetup {
        finds_tools_through_login_shell: false,
        ..setup_of(folder, &folder.0.join("multishell"), Some(account))
    }
}

async fn listening(
    folder: &BuildFolder,
    account: &StatePaths,
    idle_exit: Duration,
) -> tokio::task::JoinHandle<Result<(), HostDaemonError>> {
    let served = {
        let (folder, setup) = (folder.clone(), setup_for(folder, account));
        tokio::spawn(async move { serve_until_idle(&folder, &setup, idle_exit).await })
    };
    let is_listening = || connected_stream(&folder.socket()).is_ok();
    assert!(
        poll_until_async(PATIENCE, is_listening).await,
        "the daemon never listened"
    );
    served
}

/// A build folder and a daemon serving it, as `multishell daemon` would.
struct Serving {
    scratch: tempfile::TempDir,
    account: StatePaths,
    folder: BuildFolder,
    served: tokio::task::JoinHandle<Result<(), HostDaemonError>>,
}

impl Serving {
    async fn start(idle_exit: Duration) -> Serving {
        let scratch = short_scratch_dir("host");
        let folder = scratch.path().join("build");
        Serving::start_in(scratch, folder, idle_exit).await
    }

    async fn start_in(scratch: tempfile::TempDir, folder: PathBuf, idle_exit: Duration) -> Serving {
        let folder = BuildFolder(folder);
        let account = StatePaths::new(scratch.path().join("state"), String::new());
        let served = listening(&folder, &account, idle_exit).await;
        Serving {
            scratch,
            account,
            folder,
            served,
        }
    }

    async fn client(&self) -> Client {
        let stream = connected_stream(&self.folder.socket()).unwrap();
        stream.set_nonblocking(true).unwrap();
        let stream = tokio::net::UnixStream::from_std(stream).unwrap();
        Client::connect(stream).await.unwrap()
    }
}

#[tokio::test]
async fn a_session_outlives_the_connection_that_opened_it_and_a_later_one_attaches_to_it() {
    let serving = Serving::start(LONG_IDLE).await;
    let first = serving.client().await;
    let (session, mut attachment) = open_and_attach(
        &first,
        shell_script_in(
            serving.scratch.path(),
            "printf 'before\\n'; read line; printf 'after:%s\\n' \"$line\"; sleep 30",
        ),
    )
    .await;
    output_until(&mut attachment.updates, "before").await;
    drop(attachment);
    drop(first);

    let second = serving.client().await;
    let mut reattached = second.attach(session).await.unwrap();
    output_until(&mut reattached.updates, "before").await;
    second.send_input(session, b"typed\r".to_vec()).unwrap();

    output_until(&mut reattached.updates, "after:typed").await;
}

#[tokio::test]
async fn a_daemon_with_no_app_and_no_running_program_ends_and_takes_its_socket_with_it() {
    let serving = Serving::start(Duration::from_millis(200)).await;
    let client = serving.client().await;
    let _exited = client
        .open_session(shell_script_in(serving.scratch.path(), "exit 0"))
        .await
        .unwrap();
    drop(client);

    let ended = timeout(PATIENCE, serving.served).await;

    assert!(matches!(ended, Ok(Ok(Ok(())))), "{ended:?}");
    assert!(!serving.folder.socket().exists());
}

#[tokio::test]
async fn a_running_program_keeps_the_daemon_up_with_no_app_connected() {
    let serving = Serving::start(Duration::from_millis(200)).await;
    let client = serving.client().await;
    let session = client
        .open_session(shell_script_in(serving.scratch.path(), "sleep 30"))
        .await
        .unwrap();
    drop(client);
    tokio::time::sleep(Duration::from_secs(1)).await;

    let later = serving.client().await;

    assert!(!serving.served.is_finished());
    assert!(later.close_session(session).await.is_ok());
}

#[tokio::test]
async fn a_daemon_in_a_folder_longer_than_a_socket_address_holds_serves_its_sessions() {
    let scratch = short_scratch_dir("host");
    let folder = folder_of_length(scratch.path(), 150);
    let serving = Serving::start_in(scratch, folder, LONG_IDLE).await;
    let client = serving.client().await;

    let (_, mut attachment) = open_and_attach(
        &client,
        shell_script_in(serving.scratch.path(), "printf 'served\\n'; sleep 30"),
    )
    .await;
    output_until(&mut attachment.updates, "served").await;
}

#[tokio::test]
async fn a_second_daemon_for_the_same_build_is_refused() {
    let serving = Serving::start(LONG_IDLE).await;
    let setup = setup_for(&serving.folder, &serving.account);

    let second = serve_until_idle(&serving.folder, &setup, LONG_IDLE).await;

    assert!(
        matches!(second, Err(HostDaemonError::Socket(_))),
        "{second:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_app_opened_on_a_host_finds_no_copy_of_itself_running() {
    let serving = Serving::start(LONG_IDLE).await;
    let client = serving.client().await;
    let mut requests = client.answer_window_requests().await.unwrap();
    let answering = client.clone();
    tokio::spawn(async move {
        while let Some(asked) = requests.recv().await {
            answering.answer_window_request(asked.ask, ControlReply::done());
        }
    });
    let account_socket = serving.account.socket_file();

    let brought = tokio::task::spawn_blocking(move || {
        bring_running_copy_forward(&account_socket, Duration::from_secs(1))
    })
    .await
    .unwrap();

    assert_eq!(brought, BroughtForward::NotRunning);
}

#[tokio::test(flavor = "multi_thread")]
async fn panes_of_two_builds_serving_one_account_each_report_to_their_own() {
    let before = Serving::start(LONG_IDLE).await;
    let beside = BuildFolder(before.scratch.path().join("after"));
    let served = listening(&beside, &before.account, LONG_IDLE).await;
    let after = Serving {
        scratch: short_scratch_dir("host"),
        account: before.account.clone(),
        folder: beside,
        served,
    };

    for serving in [&before, &after] {
        let client = serving.client().await;
        let script = "printf 'socket<%s>' \"$MULTISHELL_SOCKET\"; sleep 30";
        let launch = shell_script_in(before.scratch.path(), script);
        let (_, mut attachment) = open_and_attach(&client, launch).await;

        let told = output_until(&mut attachment.updates, ">").await;

        let own = format!("socket<{}/", serving.folder.0.display());
        assert!(told.contains(&own), "{told:?} names no socket in {own:?}");
    }
}

#[tokio::test]
async fn a_shutdown_request_ends_the_daemon_and_its_sessions() {
    let serving = Serving::start(LONG_IDLE).await;
    let client = serving.client().await;
    client
        .open_session(shell_script_in(serving.scratch.path(), "sleep 30"))
        .await
        .unwrap();

    client.shut_down().await.unwrap();

    let ended = timeout(PATIENCE, serving.served).await;
    assert!(matches!(ended, Ok(Ok(Ok(())))), "{ended:?}");
    assert!(!serving.folder.socket().exists());
}

#[test]
fn the_relay_passes_on_what_arrives_after_it_started_waiting_and_what_the_daemon_answers() {
    let (relay_end, mut daemon_end) = UnixStream::pair().unwrap();
    let (input_reader, input_writer) = io::pipe().unwrap();
    let (output_reader, output_writer) = io::pipe().unwrap();
    std::thread::spawn(move || {
        relay(
            relay_end,
            std::fs::File::from(OwnedFd::from(input_reader)),
            std::fs::File::from(OwnedFd::from(output_writer)),
        )
    });
    std::thread::sleep(Duration::from_millis(200));
    let (written, wrote) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut input = input_writer;
        let _ = written.send(input.write_all(b"hello"));
    });

    assert!(
        matches!(wrote.recv_timeout(PATIENCE), Ok(Ok(()))),
        "the write into the relay's input never finished"
    );
    daemon_end.set_read_timeout(Some(PATIENCE)).unwrap();
    let mut heard = [0; 5];
    Read::read_exact(&mut daemon_end, &mut heard).unwrap();
    assert_eq!(&heard, b"hello");
    daemon_end.write_all(b"answer").unwrap();
    let mut output = output_reader;
    let mut said = vec![0; STDIO_MARKER.len() + 6];
    Read::read_exact(&mut output, &mut said).unwrap();
    assert!(said.ends_with(b"answer"));
}

#[tokio::test]
async fn a_note_for_an_agent_is_written_in_the_hosts_own_drops_directory() {
    let serving = Serving::start(LONG_IDLE).await;
    let client = serving.client().await;

    let file = client
        .write_note("review-main.md".to_owned(), "# One\n".to_owned())
        .await
        .unwrap();

    assert!(file.starts_with(serving.account.drops_directory()));
    assert!(file.ends_with("review-main.md"));
    assert_eq!(std::fs::read_to_string(file).unwrap(), "# One\n");
}
