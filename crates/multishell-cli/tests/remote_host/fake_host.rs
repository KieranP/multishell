//! A stand-in host, and what each of these tests asks of one.

use std::path::{Path, PathBuf};
use std::time::Duration;

use multishell_daemon::{
    BuildShelf, Client, HostStatus, HostsStandIn, LaunchCommand, RemoteHost, SessionLaunch,
    SessionUpdate, TerminalRules, TerminalSize,
};
use multishell_test_support::scratch::write_script;
use tempfile::TempDir;
use tokio::sync::watch;
use tokio::time::timeout;

pub const PATIENCE: Duration = Duration::from_secs(20);
pub const BUILD: &str = env!("CARGO_BIN_EXE_multishell-cli");

/// A home under `/tmp`, short enough for `sun_path`, and an ssh that logs its pid
/// there and becomes the command, as dash's `-c` would fork and keep the pipes.
pub struct FakeHost {
    pub home: TempDir,
    pub ssh: PathBuf,
}

impl FakeHost {
    pub fn new() -> FakeHost {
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

    pub fn host(&self, builds: BuildShelf) -> RemoteHost {
        RemoteHost {
            destination: "build-box".to_owned(),
            ssh: self.ssh.clone(),
            builds,
            stand_in: HostsStandIn::default(),
        }
    }

    pub fn ssh_log(&self) -> Vec<(i32, String)> {
        std::fs::read_to_string(self.home.path().join("ssh.log"))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| {
                let (pid, command) = line.split_once(' ')?;
                Some((pid.parse().ok()?, command.to_owned()))
            })
            .collect()
    }

    pub fn installed_builds(&self) -> Vec<PathBuf> {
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
pub async fn stop_daemon(client: &Client) {
    let _replied_or_hung_up = client.shut_down().await;
    timeout(PATIENCE, client.closed())
        .await
        .expect("the host's daemon never ended");
}

pub fn this_build() -> BuildShelf {
    BuildShelf::new(Some(PathBuf::from(BUILD)), None)
}

pub async fn connected(status: &mut watch::Receiver<HostStatus>, seen: &mut Vec<String>) -> Client {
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

pub async fn unreachable_reason(status: &mut watch::Receiver<HostStatus>) -> String {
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

pub fn launch(home: &Path, script: &str) -> SessionLaunch {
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

pub async fn output_until(updates: &mut tokio::sync::mpsc::Receiver<SessionUpdate>, wanted: &str) {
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
