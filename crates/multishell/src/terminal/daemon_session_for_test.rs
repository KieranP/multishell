//! A session of a daemon in the test's own process for a pane to show: `cat`,
//! which echoes what it is sent, and never the account's shell.

use std::path::PathBuf;
use std::time::Duration;

use gpui::Context;
use multishell_core::shared::terminal::TerminalSize;
use multishell_daemon::control::{ReportedState, SessionStateReport};
use multishell_daemon::test_support::launch_in;
use multishell_daemon::{
    Client, DaemonSetup, LaunchCommand, SessionId, SessionLaunch, SessionProgram, SessionState,
    SessionUpdate, connect_in_process,
};
use multishell_test_support::scratch::scratch_dir;
use multishell_test_support::wait::poll_until;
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
    pane: Uuid,
    home: TempDir,
}

impl DaemonSession {
    pub(crate) fn open() -> DaemonSession {
        let runtime = one_worker();
        let home = scratch_dir("daemon-session-for-test");
        let pane = Uuid::new_v4();
        let launch = SessionLaunch {
            pane,
            runs: SessionProgram::Command(LaunchCommand {
                program: PathBuf::from("/bin/cat"),
                arguments: Vec::new(),
            }),
            size: SIZE,
            ..launch_in(home.path())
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
            pane,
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

    pub(super) fn size(&self) -> TerminalSize {
        self.runtime
            .block_on(self.client.attach(self.id))
            .unwrap()
            .size
    }

    /// As a hook in the pane reports.
    pub(crate) fn report(&self, state: ReportedState) {
        let report = SessionStateReport {
            pane: Some(self.pane),
            ..SessionStateReport::new(state)
        };
        self.runtime.block_on(self.client.report(report)).unwrap();
    }

    /// Whether the session's dot comes to say `wanted`, `None` for no dot.
    pub(crate) fn comes_to(&self, wanted: Option<SessionState>) -> bool {
        poll_until(Duration::from_secs(10), || self.state() == wanted)
    }

    fn state(&self) -> Option<SessionState> {
        self.runtime.block_on(async {
            let mut attachment = self.client.attach(self.id).await.unwrap();
            loop {
                if let SessionUpdate::Changed(summary) = attachment.updates.recv().await.unwrap() {
                    return summary.state;
                }
            }
        })
    }

    /// What `cat`'s pty has echoed, up to `end`.
    pub(crate) fn echoed_through(&self, end: &str) -> String {
        self.echoed_times(1, end)
    }

    /// Twice for a whole line typed: once as the pty echoes it, once from `cat`.
    pub(crate) fn echoed_times(&self, times: usize, end: &str) -> String {
        let mut echoed = String::new();
        let read = async {
            loop {
                let mut attachment = self.client.attach(self.id).await.unwrap();
                // Output on its way to an earlier attachment can come first, and is in the snapshot.
                while let Some(update) = attachment.updates.recv().await {
                    if matches!(update, SessionUpdate::Snapshot(_)) {
                        echoed = update.text_for_tests().unwrap();
                        break;
                    }
                }
                if echoed.matches(end).count() >= times {
                    return;
                }
                // A line past the screen's width is told a row at a time.
                let unwrapped = echoed.replace("\r\n", "");
                if unwrapped.matches(end).count() >= times {
                    echoed = unwrapped;
                    return;
                }
                // The screen is read afresh, as the text may be part in it and part in what follows.
                while !matches!(
                    attachment.updates.recv().await.unwrap(),
                    SessionUpdate::Output(_)
                ) {}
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_echoed_in_two_parts_is_found_whole() {
        let session = DaemonSession::open();
        session.type_text("en");
        session.echoed_through("en");

        let echoed = std::thread::scope(|scope| {
            let waiting = scope.spawn(|| session.echoed_through("end"));
            std::thread::sleep(Duration::from_millis(500));
            session.type_text("d");
            waiting.join().unwrap()
        });

        assert!(echoed.contains("end"), "{echoed:?}");
    }
}
