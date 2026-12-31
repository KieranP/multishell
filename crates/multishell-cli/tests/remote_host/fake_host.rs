//! A stand-in host, and what each of these tests asks of one.

use std::path::PathBuf;
use std::time::Duration;

use multishell_daemon::{BuildShelf, Client, HostStatus, RemoteHost};
use multishell_test_support::scratch::{short_scratch_dir, write_script};
use tempfile::TempDir;
use tokio::sync::watch;
use tokio::time::timeout;

pub(crate) const PATIENCE: Duration = Duration::from_secs(20);
pub(crate) const BUILD: &str = env!("CARGO_BIN_EXE_multishell-cli");

/// A home under `/tmp`, and an ssh that logs its pid there and becomes the command, as dash's `-c`
/// would fork and keep the pipes. Each connection forwards an ssh agent of its own.
pub(crate) struct FakeHost {
    pub(crate) home: TempDir,
    pub(crate) ssh: PathBuf,
}

impl FakeHost {
    pub(crate) fn new() -> FakeHost {
        FakeHost::with_home(short_scratch_dir("host"))
    }

    pub(crate) fn with_home(home: TempDir) -> FakeHost {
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
exec env HOME='{home}' HISTFILE= SSH_AUTH_SOCK="{home}/agent.$$" /bin/sh -c "exec $*""#,
                log = log.display(),
                home = home.path().display(),
            ),
            &home.path().join("ssh"),
        )
        .unwrap();
        FakeHost { home, ssh }
    }

    pub(crate) fn host(&self, builds: BuildShelf) -> RemoteHost {
        RemoteHost {
            destination: "build-box".to_owned(),
            ssh: self.ssh.clone(),
            builds,
        }
    }

    pub(crate) fn ssh_log(&self) -> Vec<(i32, String)> {
        std::fs::read_to_string(self.home.path().join("ssh.log"))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| {
                let (pid, command) = line.split_once(' ')?;
                Some((pid.parse().ok()?, command.to_owned()))
            })
            .collect()
    }

    /// Its ssh dies, and no other reaches it until `come_back`.
    pub(crate) async fn go_away(&self, client: &Client) {
        std::fs::rename(&self.ssh, self.unreachable_ssh()).unwrap();
        self.end_connection(client).await;
    }

    pub(crate) fn come_back(&self) {
        std::fs::rename(self.unreachable_ssh(), &self.ssh).unwrap();
    }

    fn unreachable_ssh(&self) -> PathBuf {
        self.home.path().join("unreachable-ssh")
    }

    pub(crate) async fn end_connection(&self, client: &Client) {
        let relay = rustix::process::Pid::from_raw(self.latest_relay()).unwrap();
        let _ = rustix::process::kill_process(relay, rustix::process::Signal::KILL);
        timeout(PATIENCE, client.closed())
            .await
            .expect("the client never heard ssh die");
    }

    fn latest_relay(&self) -> i32 {
        let mut log = self.ssh_log().into_iter();
        let relay = log.rfind(|(_, command)| command.contains("daemon --stdio"));
        relay.unwrap().0
    }

    pub(crate) fn agent_of_latest_connection(&self) -> String {
        let agent = format!("agent.{}", self.latest_relay());
        self.home.path().join(agent).display().to_string()
    }

    pub(crate) fn installed_builds(&self) -> Vec<PathBuf> {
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
pub(crate) async fn stop_daemon(client: &Client) {
    let _replied_or_hung_up = client.shut_down().await;
    timeout(PATIENCE, client.closed())
        .await
        .expect("the host's daemon never ended");
}

pub(crate) fn this_build() -> BuildShelf {
    BuildShelf::new(Some(PathBuf::from(BUILD)), None)
}

pub(crate) async fn connected(
    status: &mut watch::Receiver<HostStatus>,
    seen: &mut Vec<String>,
) -> Client {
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

pub(crate) async fn unreachable_reason(status: &mut watch::Receiver<HostStatus>) -> String {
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
