//! A host reached through a stand-in ssh that runs each command in a scratch
//! home on this machine, with this built helper as the build to copy there.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use multishell_daemon::{
    BuildShelf, Client, HostStatus, LaunchCommand, RemoteHost, SessionLaunch, SessionUpdate,
    TerminalRules, TerminalSize, keep_connected,
};
use multishell_test_support::scratch::write_script;
use tempfile::TempDir;
use tokio::sync::watch;
use tokio::time::timeout;

const PATIENCE: Duration = Duration::from_secs(20);
const BUILD: &str = env!("CARGO_BIN_EXE_multishell-cli");

/// A home under `/tmp`, short enough for `sun_path`, and an ssh that logs its pid
/// there and becomes the command, as dash's `-c` would fork and keep the pipes.
struct FakeHost {
    home: TempDir,
    ssh: PathBuf,
}

impl FakeHost {
    fn new() -> FakeHost {
        let home = tempfile::Builder::new()
            .prefix("ms-r-")
            .tempdir_in("/tmp")
            .unwrap();
        let log = home.path().join("ssh.log");
        let ssh = write_script(
            &format!(
                r#"while [ $# -gt 0 ]; do
  case "$1" in --) shift; break ;; -o) shift 2 ;; *) shift ;; esac
done
shift
echo "$$ $*" >> '{log}'
echo 'a line a startup file printed'
cd '{home}' || exit 255
exec env HOME='{home}' HISTFILE= /bin/sh -c "exec $*""#,
                log = log.display(),
                home = home.path().display(),
            ),
            &home.path().join("ssh"),
        )
        .unwrap();
        FakeHost { home, ssh }
    }

    fn host(&self, builds: BuildShelf) -> RemoteHost {
        RemoteHost {
            destination: "build-box".to_owned(),
            ssh: self.ssh.clone(),
            builds,
        }
    }

    fn ssh_log(&self) -> Vec<(i32, String)> {
        std::fs::read_to_string(self.home.path().join("ssh.log"))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| {
                let (pid, command) = line.split_once(' ')?;
                Some((pid.parse().ok()?, command.to_owned()))
            })
            .collect()
    }

    fn installed_builds(&self) -> Vec<PathBuf> {
        let folder = self.home.path().join(".multishell-server");
        std::fs::read_dir(folder)
            .map(|entries| {
                entries
                    .filter_map(|entry| Some(entry.ok()?.path().join("multishell")))
                    .filter(|build| build.is_file())
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// The daemon may end before its reply is written, so the hang-up is the answer.
async fn stop_daemon(client: &Client) {
    let _replied_or_hung_up = client.shut_down().await;
    timeout(PATIENCE, client.closed())
        .await
        .expect("the host's daemon never ended");
}

fn this_build() -> BuildShelf {
    BuildShelf::new(Some(PathBuf::from(BUILD)), None)
}

async fn connected(status: &mut watch::Receiver<HostStatus>, seen: &mut Vec<String>) -> Client {
    let waited = timeout(PATIENCE, async {
        loop {
            let current = status.borrow_and_update().clone();
            match current {
                HostStatus::Connected(client) if !client.is_closed() => return client,
                HostStatus::Connected(_) => seen.push("connected before".to_owned()),
                HostStatus::Connecting => seen.push("connecting".to_owned()),
                HostStatus::Installing => seen.push("installing".to_owned()),
                HostStatus::Unreachable(reason) => seen.push(format!("unreachable: {reason}")),
            }
            status.changed().await.unwrap();
        }
    })
    .await;
    waited.unwrap_or_else(|_| panic!("never connected, after {seen:?}"))
}

async fn unreachable_reason(status: &mut watch::Receiver<HostStatus>) -> String {
    timeout(PATIENCE, async {
        loop {
            if let HostStatus::Unreachable(reason) = &*status.borrow_and_update() {
                return reason.clone();
            }
            status.changed().await.unwrap();
        }
    })
    .await
    .expect("never said it was unreachable")
}

fn launch(home: &Path, script: &str) -> SessionLaunch {
    SessionLaunch {
        pane: uuid::Uuid::new_v4(),
        command: Some(LaunchCommand {
            program: "/bin/sh".into(),
            arguments: vec!["-c".to_owned(), script.to_owned()],
        }),
        tab_command: None,
        action_script: None,
        shell: None,
        directory: home.to_path_buf(),
        size: TerminalSize {
            columns: 80,
            rows: 24,
            cell_width: 8,
            cell_height: 16,
        },
        environment: vec![
            ("HOME".to_owned(), home.display().to_string()),
            ("HISTFILE".to_owned(), String::new()),
        ],
        agent: None,
        colors: None,
        rules: TerminalRules::default(),
    }
}

async fn output_until(updates: &mut tokio::sync::mpsc::Receiver<SessionUpdate>, wanted: &str) {
    let mut text = String::new();
    timeout(PATIENCE, async {
        while let Some(update) = updates.recv().await {
            if let SessionUpdate::Snapshot(bytes) | SessionUpdate::Output(bytes) = update {
                text.push_str(&String::from_utf8_lossy(&bytes));
                if text.contains(wanted) {
                    return;
                }
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("never saw {wanted:?} in {text:?}"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_without_this_build_gets_a_private_copy_and_a_later_connection_finds_it_there() {
    let fake = FakeHost::new();
    let mut first_link = keep_connected(fake.host(this_build()));
    let mut seen = Vec::new();
    let first = connected(&mut first_link.status, &mut seen).await;

    let installed = fake.installed_builds();
    assert_eq!(installed.len(), 1, "{installed:?}");
    assert_eq!(
        std::fs::read(&installed[0]).unwrap(),
        std::fs::read(BUILD).unwrap()
    );
    assert!(seen.contains(&"installing".to_owned()), "{seen:?}");
    stop_daemon(&first).await;
    drop(first_link);

    let copies_before = fake
        .ssh_log()
        .iter()
        .filter(|(_, command)| command.contains("cat >"))
        .count();
    let mut second_link = keep_connected(fake.host(this_build()));
    let second = connected(&mut second_link.status, &mut Vec::new()).await;
    let copies_after = fake
        .ssh_log()
        .iter()
        .filter(|(_, command)| command.contains("cat >"))
        .count();

    assert_eq!((copies_before, copies_after), (1, 1));
    stop_daemon(&second).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_outlives_its_ssh_and_the_reconnected_app_attaches_to_it_as_it_was() {
    let fake = FakeHost::new();
    let mut link = keep_connected(fake.host(this_build()));
    let first = connected(&mut link.status, &mut Vec::new()).await;
    let session = first
        .open_session(launch(
            fake.home.path(),
            "printf 'before\\n'; read line; printf 'after:%s\\n' \"$line\"; sleep 30",
        ))
        .await
        .unwrap();
    let mut attachment = first.attach(session).await.unwrap();
    output_until(&mut attachment.updates, "before").await;

    let (relay, _) = fake
        .ssh_log()
        .into_iter()
        .rfind(|(_, command)| command.contains("daemon --stdio"))
        .unwrap();
    let relay = rustix::process::Pid::from_raw(relay).unwrap();
    let _ = rustix::process::kill_process(relay, rustix::process::Signal::KILL);
    timeout(PATIENCE, first.closed())
        .await
        .expect("the client never heard ssh die");
    let second = connected(&mut link.status, &mut Vec::new()).await;
    let mut reattached = second.attach(session).await.unwrap();
    output_until(&mut reattached.updates, "before").await;
    second.send_input(session, b"typed\r".to_vec()).unwrap();

    output_until(&mut reattached.updates, "after:typed").await;
    stop_daemon(&second).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pane_on_a_host_runs_that_hosts_own_build_as_multishell() {
    let fake = FakeHost::new();
    let mut link = keep_connected(fake.host(this_build()));
    let client = connected(&mut link.status, &mut Vec::new()).await;
    let found = fake.home.path().join("found");
    let script = format!(
        "command -v multishell > '{}'; printf 'looked.'; sleep 30",
        found.display()
    );
    let session = client
        .open_session(launch(fake.home.path(), &script))
        .await
        .unwrap();
    let mut attachment = client.attach(session).await.unwrap();
    output_until(&mut attachment.updates, "looked.").await;

    let found = std::fs::read_to_string(found).unwrap();
    let installed = fake.installed_builds();
    assert_eq!(
        std::fs::canonicalize(found.trim()).unwrap(),
        std::fs::canonicalize(&installed[0]).unwrap()
    );
    stop_daemon(&client).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_ssh_cannot_reach_is_unreachable_in_ssh_s_own_words() {
    let fake = FakeHost::new();
    let refusing = write_script(
        "echo 'ssh: connect to host build-box port 22: Connection refused' >&2\nexit 255",
        &fake.home.path().join("refusing-ssh"),
    )
    .unwrap();
    let host = RemoteHost {
        ssh: refusing,
        ..fake.host(this_build())
    };

    let reason = unreachable_reason(&mut keep_connected(host).status).await;

    assert!(reason.contains("Connection refused"), "{reason}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_this_app_has_no_build_for_is_unreachable_and_says_which_system_it_is() {
    let fake = FakeHost::new();

    let reason =
        unreachable_reason(&mut keep_connected(fake.host(BuildShelf::default())).status).await;

    let system = multishell_daemon::HostSystem::this_machine().to_string();
    assert!(reason.contains(&system), "{reason}");
    assert!(fake.installed_builds().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_let_go_of_hangs_up_even_while_another_waits_on_its_status() {
    let fake = FakeHost::new();
    let mut link = keep_connected(fake.host(this_build()));
    let client = connected(&mut link.status, &mut Vec::new()).await;
    let mut waiting = link.status.clone();

    drop(link);

    timeout(PATIENCE, client.closed())
        .await
        .expect("the host stayed connected");
    let ended = timeout(PATIENCE, waiting.changed()).await;
    assert!(matches!(ended, Ok(Err(_))), "the status went on: {ended:?}");
    let mut again = keep_connected(fake.host(this_build()));
    let stopper = connected(&mut again.status, &mut Vec::new()).await;
    stop_daemon(&stopper).await;
}
