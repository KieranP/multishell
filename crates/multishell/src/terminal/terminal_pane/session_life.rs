//! The life of a pane's session: its start, what the pane hears and asks of it, and its end.
//! See docs/design/terminals/sessions.md.

use gpui::{App, AsyncApp, Context, WeakEntity};
use multishell_core::shared::id::PaneId;
use multishell_core::shared::terminal::{TerminalRules, TerminalSize};
use multishell_daemon::{
    Client, ClientError, RequestFailure, SessionId, SessionLaunch, SessionUpdate,
};
use multishell_terminal::config::TerminalSettings;
use multishell_terminal::screen::Screen;

use super::connection::{Connection, OpenedSession};
use super::{TerminalPane, TerminalPaneEvent};
use crate::app::{log_error, log_failure};
use crate::dialogs::alert_words::{AlertWords, terminal_not_started, too_many_open_files};
use crate::hosts::{self, Hosts, WhenUnreachable};

const SHELL_FEATURES_VARIABLE: &str = "GHOSTTY_SHELL_FEATURES";

impl TerminalPane {
    pub(super) fn start(&mut self, size: TerminalSize, cx: &mut Context<Self>) {
        self.connection = Connection::Starting;
        let host = self.home.host.clone();
        let pane = self.id;
        let connecting = Hosts::when_connected(host.as_deref(), WhenUnreachable::KeepWaiting, cx);
        let launch = SessionLaunch {
            pane: self.id.uuid(),
            runs: self.run_first.session_program(),
            shell: self.home.shell.clone(),
            directory: self.home.directory.clone(),
            size,
            environment: session_environment(&self.home.environment, &self.settings),
            agent: self.agent.clone(),
            colors: Some(self.colors.told_to_programs()),
            rules: self.rules(),
        };
        cx.spawn(async move |this, cx| {
            let Some(client) = connecting.await else {
                return;
            };
            let opening = opened_while_wanted(&this, pane, host.as_deref(), client, launch, cx);
            let Some((client, session)) = opening.await else {
                return;
            };
            let _pane_gone = this.update(cx, |pane, cx| {
                pane.connection = Connection::Opened(OpenedSession {
                    client: client.clone(),
                    session,
                    opened_at: cx.background_executor().now(),
                });
                cx.emit(TerminalPaneEvent::ShellCameOrWent);
                pane.tell_new_client(cx);
            });
            follow_through_reconnects(&this, host.as_deref(), client, session, cx).await;
        })
        .detach();
    }

    /// A program draws its screen again as its height changes. The pane may be
    /// laid out anew between the two, so the second is of its size by then.
    pub(super) fn ask_for_redraw(&self, size: TerminalSize, cx: &mut Context<Self>) {
        let Some(opened) = self.connection.opened() else {
            return;
        };
        let (client, session) = (opened.client.clone(), opened.session);
        let shorter = TerminalSize {
            rows: size.rows.saturating_sub(1).max(1),
            ..size
        };
        let shortened = client.resize(session, shorter);
        cx.spawn(async move |this, cx| {
            let sent = match shortened.await {
                Ok(()) => {
                    let size = this.read_with(cx, |pane, _| pane.screen.as_ref().map(Screen::size));
                    let Ok(Some(size)) = size else {
                        return;
                    };
                    client.resize(session, size).await
                }
                Err(error) => Err(error),
            };
            if let Err(error) = sent {
                log_error("asking a program to draw its screen again", &error);
            }
        })
        .detach();
    }

    /// The user's own clear of the pane's state, for a dot they have dealt with.
    pub(crate) fn clear_state(&self, cx: &App) {
        let clear = |it: &OpenedSession| it.client.clear_state(it.session);
        self.ask_session("clearing a terminal's state", clear, cx);
    }

    pub(super) fn send_seen(&self, cx: &App) {
        let is_seen = self.is_seen;
        let tell = |it: &OpenedSession| it.client.set_seen(it.session, is_seen);
        self.ask_session("telling a terminal it is seen", tell, cx);
    }

    pub(super) fn send_visible(&self, cx: &App) {
        let is_visible = self.is_visible;
        let tell = |it: &OpenedSession| it.client.set_visible(it.session, is_visible);
        self.ask_session("telling a terminal it is on screen", tell, cx);
    }

    /// For the programs that ask the daemon, which draws nothing itself.
    pub(super) fn send_colors(&self, cx: &App) {
        let colors = self.colors.told_to_programs();
        let tell = |it: &OpenedSession| it.client.set_colors(it.session, colors);
        self.ask_session("telling a terminal its colours", tell, cx);
    }

    pub(super) fn send_rules(&self, cx: &App) {
        let rules = self.rules();
        let tell = |it: &OpenedSession| it.client.set_rules(it.session, rules);
        self.ask_session("telling a terminal its settings", tell, cx);
    }

    pub(super) fn send_size(&self, size: TerminalSize, cx: &App) {
        let resize = |it: &OpenedSession| it.client.resize(it.session, size);
        self.ask_session("resizing a terminal session", resize, cx);
    }

    pub(super) fn reset_session_screen(&self, cx: &App) {
        let reset = |it: &OpenedSession| it.client.reset_screen(it.session);
        self.ask_session("resetting a terminal", reset, cx);
    }

    pub(super) fn clear_session_screen(&self, cx: &App) {
        let clear = |it: &OpenedSession| it.client.clear_screen(it.session);
        self.ask_session("clearing a terminal's screen", clear, cx);
    }

    /// A state for the pane as its hook would send it; `None` before the
    /// shell has started, with no session there to take it.
    pub(crate) fn report_state(
        &self,
        report: multishell_daemon::control::SessionStateReport,
    ) -> Option<impl Future<Output = Result<(), ClientError>> + use<>> {
        Some(self.connection.opened()?.client.report(report))
    }

    fn rules(&self) -> TerminalRules {
        self.settings.told_to_programs(self.home.host.is_none())
    }

    /// What the daemon behind a client the pane has just been given knows nothing of yet.
    fn tell_new_client(&self, cx: &App) {
        self.send_colors(cx);
        self.send_rules(cx);
        if self.is_seen {
            self.send_seen(cx);
        }
        if !self.is_visible {
            self.send_visible(cx);
        }
    }

    /// Asks its open session for something and logs a refusal; nothing where there is none.
    fn ask_session<Asked>(
        &self,
        what: &'static str,
        ask: impl FnOnce(&OpenedSession) -> Asked,
        cx: &App,
    ) where
        Asked: Future<Output = Result<(), ClientError>> + Send + 'static,
    {
        let Some(opened) = self.connection.opened() else {
            return;
        };
        log_failure(what, ask(opened), cx);
    }
}

impl Drop for TerminalPane {
    /// A shell on another host is left running, as a quit leaves it: a pane closed owes its
    /// host a close as it leaves the store.
    fn drop(&mut self) {
        let Some(opened) = self.connection.opened() else {
            return;
        };
        match self.home.host {
            Some(_) => opened.client.let_go_of_session(opened.session),
            None => opened.close(),
        }
    }
}

/// A `term` of the user's, then what the worktree sets, then what only we know.
fn session_environment(
    home: &[(String, String)],
    settings: &TerminalSettings,
) -> Vec<(String, String)> {
    let term = settings.term.clone().map(|term| ("TERM".to_owned(), term));
    let features = settings
        .shell_integration_features
        .environment_value(settings.cursor_blinks.unwrap_or(true));
    term.into_iter()
        .chain(home.iter().cloned())
        .chain([(SHELL_FEATURES_VARIABLE.to_owned(), features)])
        .collect()
}

/// `None` where the host is quitting or the connection failed, which is no
/// reason to close the pane.
fn words_not_started(error: &ClientError) -> Option<AlertWords> {
    match error {
        ClientError::Refused(RequestFailure::LaunchFailed(reason)) => {
            Some(terminal_not_started(reason))
        }
        ClientError::Refused(RequestFailure::TooManyOpenFiles { errno }) => {
            Some(too_many_open_files(*errno))
        }
        _ => None,
    }
}

async fn reconnected(host: Option<&str>, cx: &mut AsyncApp) -> Option<Client> {
    cx.update(|cx| Hosts::when_connected(host, WhenUnreachable::KeepWaiting, cx))
        .await
}

/// The session and the daemon that opened it, asked again as a host comes back; `None` where
/// the pane has closed or its program could not start.
async fn opened_while_wanted(
    this: &WeakEntity<TerminalPane>,
    pane: PaneId,
    host: Option<&str>,
    mut client: Client,
    launch: SessionLaunch,
    cx: &mut AsyncApp,
) -> Option<(Client, SessionId)> {
    loop {
        // Closed while its host was away, so its command is no longer wanted.
        this.upgrade()?;
        let opened = client.open_session(launch.clone()).await;
        if this.upgrade().is_none() {
            end_shell_of_closed_pane(pane, host, &client, opened, cx);
            return None;
        }
        match opened {
            Ok(session) => return Some((client, session)),
            Err(error) if hosts::is_opened_again_when_back(&error, host.is_some()) => {
                client = reconnected(host, cx).await?;
            }
            Err(error) => {
                log_error("opening a terminal session", &error);
                if let Some(words) = words_not_started(&error) {
                    let _pane_gone = this.update(cx, |_, cx| {
                        cx.emit(TerminalPaneEvent::CouldNotStart(words));
                    });
                }
                return None;
            }
        }
    }
}

/// Feeds the pane until its session ends or the pane goes, over each connection to its host.
async fn follow_through_reconnects(
    this: &WeakEntity<TerminalPane>,
    host: Option<&str>,
    mut client: Client,
    session: SessionId,
    cx: &mut AsyncApp,
) {
    loop {
        let end = follow_session(this, &client, session, cx).await;
        // A prompt still up is told of again as the pane attaches.
        let _pane_gone = this.update(cx, |pane, cx| pane.set_at_password_prompt(false, cx));
        match end {
            SessionEnd::Over => return,
            SessionEnd::Disconnected if host.is_none() => return,
            SessionEnd::Disconnected => {}
        }
        let Some(back) = reconnected(host, cx).await else {
            return;
        };
        client = back;
        let has_pane = this.update(cx, |pane, cx| {
            pane.connection.reconnect(client.clone());
            pane.tell_new_client(cx);
        });
        if has_pane.is_err() {
            return;
        }
    }
}

/// `opened` on this machine or on `host`, for a pane closed before it was answered.
fn end_shell_of_closed_pane(
    pane: PaneId,
    host: Option<&str>,
    client: &Client,
    opened: Result<SessionId, ClientError>,
    cx: &mut AsyncApp,
) {
    match (host, opened) {
        (Some(host), _) => cx.update(|cx| hosts::owe_close(host, pane, cx)),
        (None, Ok(session)) => drop(client.close_session(session)),
        (None, Err(_)) => {}
    }
}

/// Why a pane stopped hearing its session.
enum SessionEnd {
    /// The session or the pane has gone, or the host would not attach the pane.
    Over,
    /// The connection to its host dropped; the session may run on there.
    Disconnected,
}

/// Attaches and feeds the pane until the session ends, the pane goes, or
/// the connection does.
async fn follow_session(
    this: &WeakEntity<TerminalPane>,
    client: &Client,
    session: SessionId,
    cx: &mut AsyncApp,
) -> SessionEnd {
    let mut attachment = match client.attach(session).await {
        Ok(attachment) => attachment,
        Err(ClientError::Refused(RequestFailure::NoSuchSession(_))) => {
            let _pane_gone = this.update(cx, |pane, cx| {
                cx.emit(match pane.home.host {
                    Some(_) => TerminalPaneEvent::SessionLost,
                    None => TerminalPaneEvent::Exited,
                });
            });
            return SessionEnd::Over;
        }
        Err(_) if client.is_closed() => return SessionEnd::Disconnected,
        Err(error) => {
            log_error("attaching to a terminal session", &error);
            return SessionEnd::Over;
        }
    };
    let size = attachment.size;
    if this
        .update(cx, |pane, cx| {
            pane.agent_directory = None;
            pane.open_screen(size, cx);
        })
        .is_err()
    {
        client.let_go_of_session(session);
        return SessionEnd::Over;
    }
    let most_in_one_turn = attachment.updates.max_capacity();
    let mut received = Vec::new();
    while attachment
        .updates
        .recv_many(&mut received, most_in_one_turn)
        .await
        > 0
    {
        let updates = std::mem::take(&mut received);
        let has_exited = updates
            .iter()
            .any(|update| matches!(update, SessionUpdate::Exited(_)));
        if this.update(cx, |pane, cx| pane.apply(updates, cx)).is_err() {
            client.let_go_of_session(session);
            return SessionEnd::Over;
        }
        if has_exited {
            return SessionEnd::Over;
        }
    }
    SessionEnd::Disconnected
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_launch_its_host_refused_says_a_terminal_could_not_start() {
        let refused = |failure| words_not_started(&ClientError::Refused(failure));
        let no_pty = RequestFailure::LaunchFailed("no ptys left".to_owned());
        let no_descriptor = RequestFailure::TooManyOpenFiles { errno: 24 };
        assert!(refused(no_pty).is_some_and(|it| it.message.contains("no ptys left")));
        assert_eq!(
            refused(no_descriptor).unwrap().message,
            "The app has too many files open: Too many open files (24). \
         Closing some terminals may free enough."
        );
        assert_eq!(refused(RequestFailure::ShuttingDown), None);
        assert_eq!(words_not_started(&ClientError::Disconnected), None);
    }

    #[test]
    fn a_session_is_told_its_terminal_only_where_the_user_names_one() {
        let home = [("PORT".to_owned(), "1".to_owned())];
        let names = |settings: &TerminalSettings| -> Vec<String> {
            session_environment(&home, settings)
                .into_iter()
                .map(|(name, _)| name)
                .collect()
        };
        let unset = TerminalSettings::default();
        let named = TerminalSettings {
            term: Some("xterm-256color".to_owned()),
            ..TerminalSettings::default()
        };

        assert_eq!(names(&unset), ["PORT", SHELL_FEATURES_VARIABLE]);
        assert_eq!(names(&named), ["TERM", "PORT", SHELL_FEATURES_VARIABLE]);
        assert_eq!(session_environment(&home, &named)[0].1, "xterm-256color");
    }
}
