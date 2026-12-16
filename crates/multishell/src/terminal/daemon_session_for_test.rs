//! A session of a daemon in the test's own process for a pane to show: `cat`,
//! which echoes what it is sent, and never the account's shell.

use std::path::PathBuf;
use std::time::Duration;

use gpui::Context;
use multishell_daemon::{
    Client, DaemonSetup, LaunchCommand, SessionId, SessionLaunch, SessionUpdate, TerminalRules,
    TerminalSize, connect_in_process,
};
use tempfile::TempDir;
use tokio::runtime::Runtime;
use uuid::Uuid;

use super::TerminalPane;

const SIZE: TerminalSize = TerminalSize {
    columns: 80,
    rows: 24,
    cell_width: 1,
    cell_height: 1,
};

fn one_worker() -> Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap()
}

pub(crate) struct DaemonSession {
    runtime: Runtime,
    pub(crate) client: Client,
    id: SessionId,
    home: TempDir,
}

impl DaemonSession {
    pub(crate) fn open() -> DaemonSession {
        let runtime = one_worker();
        let home = tempfile::tempdir().unwrap();
        let launch = SessionLaunch {
            pane: Uuid::new_v4(),
            command: Some(LaunchCommand {
                program: PathBuf::from("/bin/cat"),
                arguments: Vec::new(),
            }),
            tab_command: None,
            action_script: None,
            shell: None,
            directory: home.path().to_path_buf(),
            size: SIZE,
            environment: vec![("HOME".to_owned(), home.path().display().to_string())],
            agent: None,
            colors: None,
            rules: TerminalRules::default(),
        };
        let setup = DaemonSetup {
            drops_directory: Some(home.path().join("drops")),
            ..DaemonSetup::default()
        };
        let (client, id) = runtime.block_on(async {
            let client = connect_in_process(setup).await.unwrap();
            let id = client.open_session(launch).await.unwrap();
            (client, id)
        });
        DaemonSession {
            runtime,
            client,
            id,
            home,
        }
    }

    pub(crate) fn show_in(&self, pane: &mut TerminalPane, cx: &mut Context<TerminalPane>) {
        pane.show_session_for_test(self.client.clone(), self.id, SIZE, cx);
    }

    pub(crate) fn type_text(&self, text: &str) {
        let bytes = text.as_bytes().to_vec();
        self.client.send_input(self.id, bytes).unwrap();
    }

    /// As a host that drops off the network: its daemon and the connection go.
    pub(crate) fn lose_connection(&mut self) {
        let lost = std::mem::replace(&mut self.runtime, one_worker());
        lost.shutdown_timeout(Duration::from_secs(5));
    }

    /// Where its daemon writes the notes it is asked for.
    pub(crate) fn drops_directory(&self) -> PathBuf {
        self.home.path().join("drops")
    }

    pub(crate) fn size(&self) -> TerminalSize {
        self.runtime
            .block_on(self.client.attach(self.id))
            .unwrap()
            .size
    }

    /// What `cat`'s pty has echoed, up to `end`.
    pub(crate) fn echoed_through(&self, end: &str) -> String {
        self.echoed_times(1, end)
    }

    /// Twice for a whole line typed: once as the pty echoes it, once from `cat`.
    pub(crate) fn echoed_times(&self, times: usize, end: &str) -> String {
        let mut echoed = String::new();
        let read = async {
            let mut attachment = self.client.attach(self.id).await.unwrap();
            let mut has_snapshot = false;
            while !has_snapshot || echoed.matches(end).count() < times {
                match attachment.updates.recv().await.unwrap() {
                    // Output on its way to an earlier attachment can come first, and is in it.
                    SessionUpdate::Snapshot(bytes) => {
                        has_snapshot = true;
                        echoed = String::from_utf8_lossy(&bytes).into_owned();
                    }
                    SessionUpdate::Output(bytes) => {
                        echoed.push_str(&String::from_utf8_lossy(&bytes));
                    }
                    _ => {}
                }
            }
        };
        let limit = Duration::from_secs(10);
        let has_arrived = self
            .runtime
            .block_on(async { tokio::time::timeout(limit, read).await })
            .is_ok();
        assert!(has_arrived, "{end:?} never came: {echoed:?}");
        echoed
    }
}

impl Drop for DaemonSession {
    fn drop(&mut self) {
        let _already_closed = self.runtime.block_on(self.client.shut_down());
    }
}
