//! One pane: a daemon session, the libghostty screen fed from it, and the
//! keys, mouse and wheel that reach it. `pane_element` paints it.

mod pane_element;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{
    App, AsyncApp, Bounds, ClipboardItem, Context, EventEmitter, FocusHandle, Focusable, Font,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    Point, Render, ScrollDelta, ScrollEvent, Subscription, WeakEntity, Window, div, prelude::*,
};
use libghostty_vt::key::Key;
use libghostty_vt::terminal::ScrollViewport;
use multishell_daemon::{
    Client, ClientError, RequestFailure, SessionId, SessionLaunch, SessionSummary, SessionUpdate,
    StateNews, TerminalSize,
};
use uuid::Uuid;

use super::config::{KeybindAction, TerminalSettings};
use super::grid_geometry::{CellMetrics, GridInsets, cell_at};
use super::input::{KeyInput, key_input};
use super::screen::Screen;
use super::terminal_colors::TerminalColors;
use super::terminal_font::terminal_font;
use super::wheel_scroll::{WheelDelta, WheelScroll};
use super::{LoadedSettings, ShellHome};
use crate::app::log_error;
use crate::appearance::Appearance;
use crate::hosts::Hosts;
use crate::theme::Theme;

const KEY_CONTEXT: &str = "Terminal";
const SHELL_FEATURES_VARIABLE: &str = "GHOSTTY_SHELL_FEATURES";

pub(crate) enum TerminalPaneEvent {
    /// The program ended; Swift closes the pane then, and so does this.
    Exited,
    /// Its title, directory or state moved, to the summary it carries: a
    /// later update in the batch may have moved it on by the time it is heard.
    Changed(Box<SessionSummary>),
    /// It took the keyboard, from a click or a shortcut.
    Focused,
    /// Its dot moved in a way worth a banner, as it happened.
    News(StateNews),
}

pub(crate) struct TerminalPane {
    /// The daemon of the pane's host, as last connected.
    client: Option<Client>,
    is_quitting: Arc<AtomicBool>,
    /// What the helper and the session's hooks name the pane by.
    id: Uuid,
    home: ShellHome,
    /// Run through the shell before it takes over, as `tabs open -- COMMAND` asks.
    command: Option<Vec<String>>,
    /// The agent `command` starts, whose conversation the daemon keeps.
    agent: Option<String>,
    session: Option<SessionId>,
    screen: Option<Screen>,
    settings: TerminalSettings,
    colors: TerminalColors,
    font: Font,
    focus_handle: FocusHandle,
    /// Where the grid was last laid out, for the pointer and the next resize.
    layout: Option<PaneLayout>,
    wheel: WheelScroll,
    is_selecting: bool,
    is_starting: bool,
    summary: SessionSummary,
    /// It has the keyboard in a window being looked at, as the daemon was last told.
    is_seen: bool,
    _seen_changes: [Subscription; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct PaneLayout {
    /// The pane in the window, in points.
    bounds: Bounds<Pixels>,
    insets: GridInsets,
    cell: CellMetrics,
}

impl EventEmitter<TerminalPaneEvent> for TerminalPane {}

impl TerminalPane {
    /// The session opens at the first layout, so the shell starts at the
    /// pane's real size rather than redrawing its prompt on a resize.
    pub(crate) fn new(
        id: Uuid,
        home: ShellHome,
        command: Option<Vec<String>>,
        agent: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = cx.global::<LoadedSettings>().0.clone();
        let colors = TerminalColors::new(cx.global::<Appearance>().theme, &settings);
        let font = terminal_font(
            &settings.font_families,
            &window.text_system().all_font_names(),
        );
        let focus_handle = cx.focus_handle();
        let seen_changes = [
            cx.on_focus_in(&focus_handle, window, |pane, window, cx| {
                pane.update_seen(window, cx);
                cx.emit(TerminalPaneEvent::Focused);
            }),
            cx.on_focus_out(&focus_handle, window, |pane, _, window, cx| {
                pane.update_seen(window, cx);
            }),
            cx.observe_window_activation(window, Self::update_seen),
        ];
        Self {
            client: None,
            is_quitting: Hosts::quitting_flag(cx),
            id,
            home,
            command,
            agent,
            session: None,
            screen: None,
            settings,
            colors,
            font,
            focus_handle,
            layout: None,
            wheel: WheelScroll::default(),
            is_selecting: false,
            is_starting: false,
            summary: SessionSummary::default(),
            is_seen: false,
            _seen_changes: seen_changes,
        }
    }

    /// Where it was last laid out in the window; `None` before it has drawn.
    pub(crate) fn drawn_bounds(&self) -> Option<Bounds<Pixels>> {
        self.layout.map(|layout| layout.bounds)
    }

    /// Recolours the screen, its text and what the program drew alike.
    pub(crate) fn set_theme(&mut self, theme: &Theme, cx: &mut Context<Self>) {
        self.colors = TerminalColors::new(theme, &self.settings);
        if let Some(screen) = &mut self.screen
            && let Err(error) = screen.set_colors(&self.colors)
        {
            log_error("recolouring a terminal", &error);
        }
        cx.notify();
    }

    /// What the shell last said of its title, directory and state.
    pub(crate) fn summary(&self) -> &SessionSummary {
        &self.summary
    }

    /// The user's own clear of the pane's state, for a dot they have dealt with.
    pub(crate) fn clear_state(&self, cx: &App) {
        if let (Some(client), Some(session)) = (&self.client, self.session) {
            log_failure(
                "clearing a terminal's state",
                client.clear_state(session),
                cx,
            );
        }
    }

    /// A state for the pane as its hook would send it; `None` before the
    /// shell has started, with no session there to take it.
    pub(crate) fn report_state(
        &self,
        report: multishell_daemon::control::SessionStateReport,
    ) -> Option<impl Future<Output = Result<(), multishell_daemon::ClientError>> + use<>> {
        self.session?;
        Some(self.client.as_ref()?.report(report))
    }

    fn update_seen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_seen = self.focus_handle.is_focused(window) && window.is_window_active();
        if is_seen != self.is_seen {
            self.is_seen = is_seen;
            self.send_seen(cx);
        }
    }

    fn send_seen(&self, cx: &App) {
        if let (Some(client), Some(session)) = (&self.client, self.session) {
            let sent = client.set_seen(session, self.is_seen);
            log_failure("telling a terminal it is seen", sent, cx);
        }
    }

    fn start(&mut self, size: TerminalSize, cx: &mut Context<Self>) {
        self.is_starting = true;
        let host = self.home.host.clone();
        let connecting = Hosts::when_connected(host.as_deref(), false, cx);
        let features = self
            .settings
            .shell_integration_features
            .environment_value(self.settings.cursor_blinks.unwrap_or(true));
        let launch = SessionLaunch {
            pane: self.id,
            command: None,
            tab_command: self.command.clone(),
            shell: None,
            directory: self.home.directory.clone(),
            size,
            environment: self
                .home
                .environment
                .iter()
                .cloned()
                .chain([(SHELL_FEATURES_VARIABLE.to_owned(), features)])
                .collect(),
            agent: self.agent.clone(),
        };
        cx.spawn(async move |this, cx| {
            let Some(mut client) = connecting.await else {
                return;
            };
            let session = match client.open_session(launch).await {
                Ok(session) => session,
                Err(error) => return log_error("opening a terminal session", &error),
            };
            let is_open = this.update(cx, |pane, cx| {
                pane.client = Some(client.clone());
                pane.session = Some(session);
                if pane.is_seen {
                    pane.send_seen(cx);
                }
            });
            if is_open.is_err() {
                let _closed_or_gone = client.close_session(session).await;
                return;
            }
            loop {
                match follow_session(&this, &client, session, cx).await {
                    SessionEnd::Exited | SessionEnd::PaneClosed => return,
                    SessionEnd::Disconnected if host.is_none() => return,
                    SessionEnd::Disconnected => {}
                }
                let reconnecting =
                    cx.update(|cx| Hosts::when_connected(host.as_deref(), false, cx));
                let Some(reconnected) = reconnecting.await else {
                    return;
                };
                client = reconnected;
                let has_pane = this.update(cx, |pane, cx| {
                    pane.client = Some(client.clone());
                    if pane.is_seen {
                        pane.send_seen(cx);
                    }
                });
                if has_pane.is_err() {
                    let _closed_or_gone = client.close_session(session).await;
                    return;
                }
            }
        })
        .detach();
    }

    /// A fresh screen each attach, as the snapshot that follows redraws it whole.
    fn open_screen(&mut self, size: TerminalSize, cx: &mut Context<Self>) {
        match Screen::new(size, &self.settings, &self.colors) {
            Ok(screen) => self.screen = Some(screen),
            Err(error) => log_error("starting a terminal screen", &error),
        }
        cx.notify();
    }

    fn apply(&mut self, updates: Vec<SessionUpdate>, cx: &mut Context<Self>) {
        for update in updates {
            match update {
                SessionUpdate::Snapshot(bytes) | SessionUpdate::Output(bytes) => {
                    if let Some(screen) = &mut self.screen {
                        screen.write(&bytes);
                        if self.settings.scroll_to_bottom.on_output {
                            screen.scroll(ScrollViewport::Bottom);
                        }
                    }
                }
                SessionUpdate::Changed(summary) => {
                    self.summary = summary.clone();
                    cx.emit(TerminalPaneEvent::Changed(Box::new(summary)));
                }
                SessionUpdate::News(news) => cx.emit(TerminalPaneEvent::News(news)),
                SessionUpdate::Exited(_) => cx.emit(TerminalPaneEvent::Exited),
            }
        }
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn apply_for_test(&mut self, updates: Vec<SessionUpdate>, cx: &mut Context<Self>) {
        self.apply(updates, cx);
    }

    /// Called from layout, so a new size reaches the shell before the next frame.
    fn fit(&mut self, layout: PaneLayout, size: TerminalSize, cx: &mut Context<Self>) {
        self.layout = Some(layout);
        if self.session.is_none() && !self.is_starting {
            self.start(size, cx);
            return;
        }
        let (Some(screen), Some(session), Some(client)) =
            (&mut self.screen, self.session, &self.client)
        else {
            return;
        };
        if screen.size() == size {
            return;
        }
        if let Err(error) = screen.resize(size) {
            return log_error("resizing a terminal screen", &error);
        }
        log_failure(
            "resizing a terminal session",
            client.resize(session, size),
            cx,
        );
    }

    fn send(&self, bytes: Vec<u8>) {
        if bytes.is_empty() {
            return;
        }
        if let (Some(client), Some(session)) = (&self.client, self.session)
            && let Err(error) = client.send_input(session, bytes)
        {
            log_error("sending input to a terminal session", &error);
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = key_input(&event.keystroke) else {
            return;
        };
        cx.stop_propagation();
        if let Some(action) = self.settings.keybinds.action_for_key(&input).cloned() {
            self.run_keybind(action, cx);
            return;
        }
        self.type_key(&input, cx);
    }

    fn type_key(&mut self, input: &KeyInput, cx: &mut Context<Self>) {
        let Some(screen) = &mut self.screen else {
            return;
        };
        let bytes = match screen.encode_key(input) {
            Ok(bytes) => bytes,
            Err(error) => return log_error("encoding a key", &error),
        };
        if bytes.is_empty() {
            return;
        }
        if self.settings.selection_clear_on_typing {
            screen.clear_selection();
        }
        if self.settings.scroll_to_bottom.on_keystroke {
            screen.scroll(ScrollViewport::Bottom);
        }
        self.send(bytes);
        cx.notify();
    }

    /// Actions about fonts, prompts and mouse reporting come with those
    /// features; until then their keys do nothing.
    fn run_keybind(&mut self, action: KeybindAction, cx: &mut Context<Self>) {
        let Some(screen) = &mut self.screen else {
            return;
        };
        let rows = screen.size().rows as isize;
        match action {
            KeybindAction::CopyToClipboard => {
                if let Some(text) = screen.selected_text() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
            }
            KeybindAction::PasteFromClipboard | KeybindAction::PasteFromSelection => {
                let text = cx.read_from_clipboard().and_then(|item| item.text());
                if let Some(text) = text {
                    let bytes = screen.encode_paste(&text);
                    screen.scroll(ScrollViewport::Bottom);
                    self.send(bytes);
                }
            }
            KeybindAction::SelectAll => screen.select_all(),
            KeybindAction::ScrollToTop => screen.scroll(ScrollViewport::Top),
            KeybindAction::ScrollToBottom => screen.scroll(ScrollViewport::Bottom),
            KeybindAction::ScrollPageUp => screen.scroll(ScrollViewport::Delta(-rows)),
            KeybindAction::ScrollPageDown => screen.scroll(ScrollViewport::Delta(rows)),
            KeybindAction::ScrollPageFractional(fraction) => {
                let delta = (rows as f32 * fraction).round() as isize;
                screen.scroll(ScrollViewport::Delta(delta));
            }
            KeybindAction::ScrollPageLines(lines) => {
                screen.scroll(ScrollViewport::Delta(lines as isize));
            }
            KeybindAction::WriteBytes(bytes) => self.send(bytes),
            KeybindAction::ClearScreen
            | KeybindAction::Reset
            | KeybindAction::JumpToPrompt(_)
            | KeybindAction::IncreaseFontSize(_)
            | KeybindAction::DecreaseFontSize(_)
            | KeybindAction::ResetFontSize
            | KeybindAction::ToggleMouseReporting
            | KeybindAction::Ignore => {}
        }
        cx.notify();
    }

    fn grid_point(&self, position: Point<Pixels>) -> Option<super::screen::GridPoint> {
        let layout = self.layout?;
        let size = self.screen.as_ref()?.size();
        let x = f32::from(position.x - layout.bounds.origin.x);
        let y = f32::from(position.y - layout.bounds.origin.y);
        Some(cell_at(x, y, layout.insets, layout.cell, size))
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        let Some(point) = self.grid_point(event.position) else {
            return;
        };
        if let Some(screen) = &mut self.screen {
            screen.selection_press(point);
            self.is_selecting = true;
            cx.notify();
        }
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.is_selecting || event.pressed_button != Some(MouseButton::Left) {
            return;
        }
        let Some(point) = self.grid_point(event.position) else {
            return;
        };
        if let Some(screen) = &mut self.screen {
            screen.selection_drag(point);
            cx.notify();
        }
    }

    fn mouse_up(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.is_selecting) {
            return;
        }
        let Some(point) = self.grid_point(event.position) else {
            return;
        };
        if let Some(screen) = &mut self.screen {
            screen.selection_release(point);
            cx.notify();
        }
    }

    /// The other screen with alternate scroll on takes the wheel as arrow
    /// keys; anywhere else it moves through the scrollback.
    fn scroll_wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (Some(layout), Some(screen)) = (self.layout, &mut self.screen) else {
            return;
        };
        let delta = match event.delta {
            ScrollDelta::Lines(lines) => WheelDelta::Lines(lines.y),
            ScrollDelta::Pixels(points) => WheelDelta::Points(f32::from(points.y)),
        };
        let rows = self.wheel.rows(
            delta,
            layout.cell.height,
            self.settings.mouse_scroll_multiplier,
        );
        if rows == 0 {
            return;
        }
        if screen.takes_wheel_as_arrows() {
            let (key, name) = if rows > 0 {
                (Key::ArrowUp, "up")
            } else {
                (Key::ArrowDown, "down")
            };
            let arrow = KeyInput {
                key,
                modifiers: gpui::Modifiers::default(),
                text: None,
                unshifted: None,
            };
            let mut bytes = Vec::new();
            for _ in 0..rows.unsigned_abs() {
                match screen.encode_key(&arrow) {
                    Ok(encoded) => bytes.extend(encoded),
                    Err(error) => return log_error(&format!("encoding {name}"), &error),
                }
            }
            self.send(bytes);
        } else {
            screen.scroll(ScrollViewport::Delta(-(rows as isize)));
            cx.notify();
        }
    }
}

/// The request goes as it is made; only a failure is awaited, to be logged.
fn log_failure(
    what: &'static str,
    request: impl Future<Output = Result<(), ClientError>> + Send + 'static,
    cx: &App,
) {
    cx.background_spawn(async move {
        if let Err(error) = request.await {
            log_error(what, &error);
        }
    })
    .detach();
}

impl Focusable for TerminalPane {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Drop for TerminalPane {
    /// A closed tab's shell is hung up; the request goes as it is made. A
    /// remote shell outlives the app's quit, as its host's daemon does.
    fn drop(&mut self) {
        let outlives_quit = self.home.host.is_some() && self.is_quitting.load(Ordering::SeqCst);
        if let (Some(client), Some(session)) = (&self.client, self.session)
            && !outlives_quit
        {
            drop(client.close_session(session));
        }
    }
}

/// Why a pane stopped hearing its session.
enum SessionEnd {
    Exited,
    PaneClosed,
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
            let _pane_gone = this.update(cx, |_, cx| cx.emit(TerminalPaneEvent::Exited));
            return SessionEnd::Exited;
        }
        Err(_) if client.is_closed() => return SessionEnd::Disconnected,
        Err(error) => {
            log_error("attaching to a terminal session", &error);
            return SessionEnd::PaneClosed;
        }
    };
    let size = attachment.size;
    if this
        .update(cx, |pane, cx| pane.open_screen(size, cx))
        .is_err()
    {
        let _closed_or_gone = client.close_session(session).await;
        return SessionEnd::PaneClosed;
    }
    while let Some(first) = attachment.updates.recv().await {
        let mut updates = vec![first];
        while let Ok(next) = attachment.updates.try_recv() {
            updates.push(next);
        }
        let has_exited = updates
            .iter()
            .any(|update| matches!(update, SessionUpdate::Exited(_)));
        if this.update(cx, |pane, cx| pane.apply(updates, cx)).is_err() {
            let _closed_or_gone = client.close_session(session).await;
            return SessionEnd::PaneClosed;
        }
        if has_exited {
            return SessionEnd::Exited;
        }
    }
    SessionEnd::Disconnected
}

impl Render for TerminalPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("terminal-pane")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .size_full()
            .bg(pane_element::hsla(self.colors.background))
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_scroll(cx.listener(Self::scroll_wheel))
            .child(pane_element::grid(cx.entity()))
    }
}
