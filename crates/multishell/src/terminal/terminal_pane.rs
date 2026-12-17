//! One pane: a daemon session, the libghostty screen fed from it, and the
//! keys, mouse and wheel that reach it. `pane_element` paints it.

mod dropped_files;
mod early_exit;
mod find;
mod focus_marks;
mod helper_input;
mod keybind_actions;
mod keyboard;
mod pane_element;
mod pointer;
mod program_clipboard;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, AsyncApp, Bounds, Context, EventEmitter, FocusHandle, Focusable, IntoElement, MouseButton,
    NavigationDirection, Pixels, Point, Render, Size, Subscription, Task, WeakEntity, Window, div,
    prelude::*, px,
};
use libghostty_vt::terminal::ScrollViewport;
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_core::shared::id::SessionId as PaneId;
use multishell_daemon::{
    Client, ClientError, RequestFailure, SessionId, SessionLaunch, SessionSummary, SessionUpdate,
    StateNews, TerminalRules, TerminalSize,
};
use uuid::Uuid;

use super::active_keybinds::ActiveKeybinds;
use super::cell_sprites::{CellSprites, SpriteMetrics};
use super::config::{KeybindAction, TerminalSettings};
use super::cursor_blink::CursorBlink;
use super::grid_geometry::{CellMetrics, GridInsets, SurfaceSize, cell_at};
use super::named_faces::{KnownNamedFaces, named_face};
use super::screen::Screen;
use super::secure_entry;
use super::terminal_colors::TerminalColors;
use super::terminal_font::{ChosenFont, TerminalFonts, terminal_fonts};
use super::{LoadedSettings, ShellHome, queue_settings_reread};
use crate::alert_words::{AlertWords, terminal_not_started, too_many_open_files};
use crate::app::log_error;
use crate::appearance::Appearance;
use crate::components::context_menu::has_open_menu;
use crate::components::text_field;
use crate::debug_tools::LivePane;
use crate::find::{CloseFind, FindNext, FindPrevious, OpenFind};
use crate::hosts::{self, Hosts, PaneEnd};
use crate::theme::Theme;
use crate::workspace_state::WorkspaceState;
use find::PaneFind;
pub(crate) use find::{FIND_FIELD_KEY_CONTEXT, FIND_KEY_CONTEXT};
pub(crate) use focus_marks::FocusMarks;
use keyboard::{InputSource, KeyboardState};
pub(crate) use pointer::AUTOSCROLL_INTERVAL;
use pointer::PointerState;

const KEY_CONTEXT: &str = "Terminal";
/// In place of what a session showed before, where its snapshot cannot be read.
const NOT_RESTORED: &[u8] =
    b"[Multishell could not bring back what this terminal showed before]\r\n";
pub(crate) const PANE_SELECTOR: &str = "terminal-pane";
const SHELL_FEATURES_VARIABLE: &str = "GHOSTTY_SHELL_FEATURES";

/// What the pane's shell runs before the user has it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum RunFirst {
    #[default]
    Nothing,
    /// Words, as `tabs open -- COMMAND` asks.
    Command(Vec<String>),
    /// A project action's sh script.
    Action(String),
}

impl RunFirst {
    fn command(&self) -> Option<Vec<String>> {
        match self {
            RunFirst::Command(words) => Some(words.clone()),
            RunFirst::Nothing | RunFirst::Action(_) => None,
        }
    }

    fn action_script(&self) -> Option<String> {
        match self {
            RunFirst::Action(script) => Some(script.clone()),
            RunFirst::Nothing | RunFirst::Command(_) => None,
        }
    }
}

pub(crate) enum TerminalPaneEvent {
    Started,
    /// Its host could not start its program, in the host's words.
    CouldNotStart(AlertWords),
    /// The program ended, or a key was pressed over the notice of one that
    /// failed at its start: the pane closes.
    Exited,
    /// Its title, directory or state moved, to the summary it carries: a
    /// later update in the batch may have moved it on by the time it is heard.
    Changed(Box<SessionSummary>),
    /// It took the keyboard, from a click or a shortcut.
    Focused,
    /// Text a program could run as it lands, which waits for the user's yes.
    UnsafePaste(String),
    /// What an `all:` keybind did here, which every other pane is to do.
    KeybindForOtherPanes(Vec<KeybindAction>),
    /// Its dot moved in a way worth a banner, as it happened.
    News(StateNews),
}

pub(crate) struct TerminalPane {
    /// The daemon of the pane's host, as last connected.
    client: Option<Client>,
    ending: PaneEnd,
    /// What the helper and the session's hooks name the pane by.
    id: Uuid,
    home: ShellHome,
    run_first: RunFirst,
    /// The agent `run_first` starts, whose conversation the daemon keeps.
    agent: Option<String>,
    session: Option<SessionId>,
    /// When its host said the session had started.
    opened_at: Option<Instant>,
    /// The notice of it is up and the session gone; the next key closes the pane.
    has_failed_at_start: bool,
    screen: Option<Screen>,
    settings: TerminalSettings,
    colors: TerminalColors,
    chosen_font: ChosenFont,
    fonts: Rc<TerminalFonts>,
    /// Kept between paints, and replaced as the cell's size changes.
    sprites: Option<Rc<RefCell<CellSprites>>>,
    /// What Ghostty's font size keybinds set, which as in Ghostty a change
    /// to the settings leaves alone; `None` draws at the chosen size.
    font_size_by_key: Option<f32>,
    focus_handle: FocusHandle,
    /// Where the grid was last laid out, for the pointer and the next resize.
    layout: Option<PaneLayout>,
    pointer: PointerState,
    /// Ghostty's `toggle_mouse_reporting`, which a reread of the file keeps.
    mouse_reporting_toggle: Option<bool>,
    keyboard: KeyboardState,
    find: PaneFind,
    focus_marks: FocusMarks,
    blink: CursorBlink,
    /// Until an animation on screen shows its next frame.
    image_timer: Option<Task<()>>,
    /// Repaints at each change of a blinking cursor while the pane has the keyboard.
    blink_timer: Option<Task<()>>,
    is_starting: bool,
    _undrawn_start: Task<()>,
    summary: SessionSummary,
    /// Where the agent at the prompt says it runs, which its mentions are
    /// relative to.
    agent_directory: Option<PathBuf>,
    /// It has the keyboard in a window being looked at, as the daemon was last told.
    is_seen: bool,
    _subscriptions: [Subscription; 8],
}

/// Long enough for a pane in view to be laid out first.
const UNDRAWN_START_DELAY: Duration = Duration::from_millis(100);
/// The Swift app's panes took this size until they were shown.
const UNDRAWN_BOUNDS: Bounds<Pixels> = Bounds {
    origin: Point {
        x: px(0.0),
        y: px(0.0),
    },
    size: Size {
        width: px(800.0),
        height: px(600.0),
    },
};

#[derive(Clone, Copy, Debug, PartialEq)]
struct PaneLayout {
    /// The pane in the window, in points.
    bounds: Bounds<Pixels>,
    insets: GridInsets,
    cell: CellMetrics,
    surface: SurfaceSize,
}

impl EventEmitter<TerminalPaneEvent> for TerminalPane {}

#[cfg(test)]
impl TerminalPane {
    pub(crate) fn run_first_for_test(&self) -> &RunFirst {
        &self.run_first
    }
}

impl TerminalPane {
    /// The session opens at the first layout, so the shell starts at the pane's real
    /// size rather than redrawing its prompt on a resize; one left undrawn at a set size.
    pub(crate) fn new(
        id: Uuid,
        home: ShellHome,
        run_first: RunFirst,
        agent: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = cx.global::<LoadedSettings>().settings.clone();
        let colors = TerminalColors::new(cx.global::<Appearance>().theme, &settings);
        let chosen_font = ChosenFont::saved(cx);
        let fonts = drawn_fonts(&chosen_font, &settings, window, cx);
        let focus_handle = cx.focus_handle();
        let pane = cx.entity_id();
        let subscriptions = [
            cx.on_focus_in(&focus_handle, window, |pane, window, cx| {
                pane.follow_focus(pane.is_focused(window), window, cx);
                cx.emit(TerminalPaneEvent::Focused);
            }),
            cx.on_focus_out(&focus_handle, window, |pane, _, window, cx| {
                // A pane taken off the window while focused still reads as focused.
                pane.follow_focus(false, window, cx);
            }),
            cx.observe_window_activation(window, |pane, window, cx| {
                pane.follow_focus(pane.is_focused(window), window, cx);
                if window.is_window_active() {
                    queue_settings_reread(cx);
                }
            }),
            cx.observe_global_in::<LoadedSettings>(window, Self::take_settings),
            cx.observe_global_in::<WorkspaceState>(window, Self::follow_chosen_font),
            cx.observe_global_in::<KnownNamedFaces>(window, Self::follow_named_faces),
            cx.on_release(move |_, cx| {
                pointer::give_up_pointer_hiding(pane, cx);
                secure_entry::follow(pane, false, cx);
            }),
            Self::intercept_keys(window, cx),
        ];
        Self {
            client: None,
            ending: Hosts::pane_end(cx),
            id,
            home,
            run_first,
            agent,
            session: None,
            opened_at: None,
            has_failed_at_start: false,
            screen: None,
            settings,
            colors,
            chosen_font,
            fonts,
            sprites: None,
            font_size_by_key: None,
            focus_handle,
            layout: None,
            pointer: PointerState::default(),
            mouse_reporting_toggle: None,
            keyboard: KeyboardState::default(),
            find: PaneFind::default(),
            focus_marks: FocusMarks::default(),
            blink: CursorBlink::new(Instant::now()),
            image_timer: None,
            blink_timer: None,
            is_starting: false,
            _undrawn_start: Self::start_once_left_undrawn(window, cx),
            summary: SessionSummary::default(),
            agent_directory: None,
            is_seen: false,
            _subscriptions: subscriptions,
        }
    }

    /// A command opened out of sight runs at once, not when its pane is first looked at.
    fn start_once_left_undrawn(window: &Window, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn_in(window, async move |pane, cx| {
            cx.background_executor().timer(UNDRAWN_START_DELAY).await;
            let _pane_gone = pane.update_in(cx, |pane, window, cx| {
                if pane.session.is_some() || pane.is_starting {
                    return;
                }
                if let Some(grid) = pane_element::laid_out(pane, UNDRAWN_BOUNDS, window) {
                    pane.start(grid.size, cx);
                }
            });
        })
    }

    fn intercept_keys(window: &Window, cx: &mut Context<Self>) -> Subscription {
        let own_window = window.window_handle();
        let pane = cx.weak_entity();
        cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() != own_window || has_open_menu(window, cx) {
                return;
            }
            let is_taken = pane.update(cx, |pane, cx| {
                pane.focus_handle.is_focused(window)
                    && pane.take_key_before_app(&event.keystroke, window, cx)
            });
            if is_taken.unwrap_or(false) {
                cx.stop_propagation();
            }
        })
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
        self.send_colors(cx);
        self.recolor_find_field(cx);
        cx.notify();
    }

    /// The user's Ghostty file changed: the theme goes back over it, and
    /// the font follows it.
    fn take_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = cx.global::<LoadedSettings>().settings.clone();
        self.colors = TerminalColors::new(cx.global::<Appearance>().theme, &settings);
        self.fonts = drawn_fonts(&self.chosen_font, &settings, window, cx);
        if let Some(screen) = &mut self.screen
            && let Err(error) = screen.set_settings(&settings, &self.colors)
        {
            log_error("applying the terminal settings", &error);
        }
        self.settings = settings;
        self.send_rules(cx);
        self.keyboard.keybinds = ActiveKeybinds::default();
        if self.keyboard.has_keyboard() {
            self.follow_pointer_hiding(cx);
        }
        self.follow_secure_entry(cx);
        self.send_colors(cx);
        cx.notify();
    }

    /// The next layout measures the new cells and resizes the session to them.
    fn follow_chosen_font(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = ChosenFont::saved(cx);
        if chosen == self.chosen_font {
            return;
        }
        self.fonts = drawn_fonts(&chosen, &self.settings, window, cx);
        self.chosen_font = chosen;
        cx.notify();
    }

    /// A face the user's file names was found among those installed.
    fn follow_named_faces(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fonts = drawn_fonts(&self.chosen_font, &self.settings, window, cx);
        if fonts != self.fonts {
            self.fonts = fonts;
            cx.notify();
        }
    }

    fn font_size(&self) -> f32 {
        self.font_size_by_key.unwrap_or(self.chosen_font.size)
    }

    /// Whether this pane's cursor blinks now: it has the keyboard of a
    /// window in front.
    fn is_focused(&self, window: &Window) -> bool {
        self.focus_handle.is_focused(window) && window.is_window_active()
    }

    /// Ghostty lights the cursor as the keyboard comes back and stops the
    /// blink while it is away.
    fn follow_focus(&mut self, has_keyboard: bool, window: &Window, cx: &mut Context<Self>) {
        self.keyboard_came_or_went(has_keyboard, window, cx);
        if has_keyboard {
            self.relight_cursor(cx);
        } else {
            self.blink_timer = None;
        }
        cx.notify();
    }

    fn relight_cursor(&mut self, cx: &mut Context<Self>) {
        self.blink.relight(Instant::now());
        self.schedule_blink(cx);
    }

    fn schedule_blink(&mut self, cx: &mut Context<Self>) {
        let delay = self.blink.until_next_change(Instant::now());
        self.blink_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _pane_gone = this.update(cx, |pane, cx| {
                if pane
                    .screen
                    .as_mut()
                    .is_some_and(|screen| screen.cursor_blinks())
                {
                    cx.notify();
                }
                pane.schedule_blink(cx);
            });
        }));
    }

    /// Called as the pane is drawn, so a hidden one plays nothing.
    fn play_images(&mut self, cx: &mut Context<Self>) {
        let next = self.screen.as_mut().and_then(|screen| {
            let opened_for = screen.opened_for();
            screen.advance_animations(opened_for)
        });
        self.image_timer = next.map(|delay| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(delay).await;
                let _pane_gone = this.update(cx, |_, cx| cx.notify());
            })
        });
    }

    /// What the shell last said of its title, directory and state.
    pub(crate) fn summary(&self) -> &SessionSummary {
        &self.summary
    }

    pub(crate) fn has_shell(&self) -> bool {
        self.session.is_some()
    }

    pub(crate) fn live_pane(&self, pane: PaneId) -> Option<LivePane> {
        Some(LivePane {
            pane,
            session: self.session?,
            is_local: self.home.host.is_none(),
            terminal_memory: self.screen.as_ref().and_then(Screen::memory),
        })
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

    /// The tabs say, as they draw the pane, whether it is the one focused.
    pub(crate) fn set_focus_marks(&mut self, marks: FocusMarks) {
        self.focus_marks = marks;
    }

    /// The workspace says which pane is looked at, wherever the keyboard is.
    pub(crate) fn set_seen(&mut self, is_seen: bool, cx: &App) {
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

    /// For the programs that ask the daemon, which draws nothing itself.
    fn send_colors(&self, cx: &App) {
        if let (Some(client), Some(session)) = (&self.client, self.session) {
            let sent = client.set_colors(session, self.colors.told_to_programs());
            log_failure("telling a terminal its colours", sent, cx);
        }
    }

    fn rules(&self) -> TerminalRules {
        self.settings.told_to_programs(self.home.host.is_none())
    }

    fn send_rules(&self, cx: &App) {
        if let (Some(client), Some(session)) = (&self.client, self.session) {
            let sent = client.set_rules(session, self.rules());
            log_failure("telling a terminal its settings", sent, cx);
        }
    }

    pub(super) fn id(&self) -> Uuid {
        self.id
    }

    fn start(&mut self, size: TerminalSize, cx: &mut Context<Self>) {
        self.is_starting = true;
        let host = self.home.host.clone();
        let connecting = Hosts::when_connected(host.as_deref(), false, cx);
        let launch = SessionLaunch {
            pane: self.id,
            command: None,
            tab_command: self.run_first.command(),
            action_script: self.run_first.action_script(),
            shell: self.home.shell.clone(),
            directory: self.home.directory.clone(),
            size,
            environment: session_environment(&self.home.environment, &self.settings),
            agent: self.agent.clone(),
            colors: Some(self.colors.told_to_programs()),
            rules: self.rules(),
        };
        cx.spawn(async move |this, cx| {
            let Some(mut client) = connecting.await else {
                return;
            };
            let session = loop {
                match client.open_session(launch.clone()).await {
                    Ok(session) => break session,
                    Err(error) if hosts::is_opened_again_when_back(&error, host.is_some()) => {
                        let reconnecting =
                            cx.update(|cx| Hosts::when_connected(host.as_deref(), false, cx));
                        let Some(reconnected) = reconnecting.await else {
                            return;
                        };
                        client = reconnected;
                    }
                    Err(error) => {
                        log_error("opening a terminal session", &error);
                        if let Some(words) = words_not_started(&error) {
                            let _pane_gone = this.update(cx, |_, cx| {
                                cx.emit(TerminalPaneEvent::CouldNotStart(words));
                            });
                        }
                        return;
                    }
                }
            };
            let is_open = this.update(cx, |pane, cx| {
                pane.client = Some(client.clone());
                pane.session = Some(session);
                pane.opened_at = Some(cx.background_executor().now());
                cx.emit(TerminalPaneEvent::Started);
                pane.send_colors(cx);
                pane.send_rules(cx);
                if pane.is_seen {
                    pane.send_seen(cx);
                }
            });
            if is_open.is_err() {
                let _closed_or_gone = client.close_session(session).await;
                return;
            }
            loop {
                let end = follow_session(&this, &client, session, cx).await;
                // A prompt still up is told of again as the pane attaches.
                let _pane_gone = this.update(cx, |pane, cx| pane.set_at_password_prompt(false, cx));
                match end {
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
                    pane.send_colors(cx);
                    pane.send_rules(cx);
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

    /// Shown until the snapshot comes, which takes its place.
    fn open_screen(&mut self, size: TerminalSize, cx: &mut Context<Self>) {
        match Screen::new(size, &self.settings, &self.colors) {
            Ok(screen) => self.screen = Some(screen),
            Err(error) => log_error("starting a terminal screen", &error),
        }
        self.search(cx);
        cx.notify();
    }

    /// Starts the screen over: output that came first, for an earlier attach
    /// on this connection, is in the snapshot too.
    fn restore_screen(&mut self, snapshot: &[u8], cx: &mut Context<Self>) {
        let Some(size) = self.screen.as_ref().map(Screen::size) else {
            return;
        };
        match Screen::restored(snapshot, size, &self.settings, &self.colors) {
            Ok(screen) => {
                self.screen = Some(screen);
                self.search(cx);
            }
            Err(error) => {
                log_error("restoring a terminal from its session", &error);
                self.open_screen(size, cx);
                if let Some(screen) = &mut self.screen {
                    screen.write(NOT_RESTORED);
                }
                self.ask_for_redraw(size, cx);
            }
        }
        if self.screen.as_ref().is_some_and(Screen::reports_focus) {
            self.report_focus();
        }
        self.blink.relight(Instant::now());
    }

    /// A program draws its screen again as its height changes.
    fn ask_for_redraw(&self, size: TerminalSize, cx: &App) {
        let (Some(session), Some(client)) = (self.session, self.client.clone()) else {
            return;
        };
        let shorter = TerminalSize {
            rows: size.rows.saturating_sub(1).max(1),
            ..size
        };
        log_failure(
            "asking a program to draw its screen again",
            async move {
                client.resize(session, shorter).await?;
                client.resize(session, size).await
            },
            cx,
        );
    }

    fn apply(&mut self, updates: Vec<SessionUpdate>, cx: &mut Context<Self>) {
        let changes_nothing_drawn = updates
            .iter()
            .all(|update| matches!(update, SessionUpdate::AgentDirectoryMoved(_)));
        for update in updates {
            match update {
                SessionUpdate::Snapshot(snapshot) => self.restore_screen(&snapshot, cx),
                SessionUpdate::Output(bytes) => {
                    let mut asks_for_focus = false;
                    if let Some(screen) = &mut self.screen {
                        let already_asked = screen.reports_focus();
                        screen.write(&bytes);
                        asks_for_focus = screen.reports_focus() && !already_asked;
                        if self.settings.scroll_to_bottom.on_output {
                            screen.scroll(ScrollViewport::Bottom);
                        }
                    }
                    if asks_for_focus {
                        self.report_focus();
                    }
                    self.take_clipboard_answer(cx);
                    self.blink.relight(Instant::now());
                }
                SessionUpdate::Changed(summary) => {
                    self.summary = summary.clone();
                    cx.emit(TerminalPaneEvent::Changed(Box::new(summary)));
                }
                SessionUpdate::News(news) => cx.emit(TerminalPaneEvent::News(news)),
                SessionUpdate::AgentDirectoryMoved(directory) => self.agent_directory = directory,
                SessionUpdate::ClipboardRequested(request) => self.offer_clipboard(request, cx),
                SessionUpdate::PasswordPrompt(is_up) => self.set_at_password_prompt(is_up, cx),
                SessionUpdate::Exited(exit) => {
                    self.set_at_password_prompt(false, cx);
                    self.program_ended(exit, cx);
                }
            }
        }
        if changes_nothing_drawn {
            return;
        }
        self.search_on(cx);
        cx.notify();
    }

    /// A shell running, with no daemon in the test to run one.
    #[cfg(test)]
    pub(crate) fn hold_shell_for_test(&mut self) {
        self.session = serde_json::from_value(serde_json::json!(1)).ok();
    }

    #[cfg(test)]
    pub(crate) fn is_seen_for_test(&self) -> bool {
        self.is_seen
    }

    #[cfg(test)]
    pub(crate) fn toggle_mouse_reporting_for_test(&mut self, cx: &mut Context<Self>) {
        self.toggle_mouse_reporting();
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn reports_mouse_for_test(&self) -> bool {
        self.reports_mouse()
    }

    #[cfg(test)]
    pub(crate) fn holds_a_button_for_test(&self) -> bool {
        self.pointer.is_holding_a_button()
    }

    #[cfg(test)]
    pub(crate) fn show_session_for_test(
        &mut self,
        client: Client,
        session: SessionId,
        size: TerminalSize,
        cx: &mut Context<Self>,
    ) {
        self.client = Some(client);
        self.session = Some(session);
        self.open_screen(size, cx);
    }

    /// Opens a screen of its own for `output`, no daemon running in the test.
    #[cfg(test)]
    pub(crate) fn print_for_test(&mut self, output: &str, cx: &mut Context<Self>) {
        let size = TerminalSize {
            columns: 60,
            rows: 10,
            cell_width: 8,
            cell_height: 16,
        };
        self.open_screen(size, cx);
        self.apply(vec![SessionUpdate::Output(output.as_bytes().to_vec())], cx);
    }

    #[cfg(test)]
    pub(crate) fn shows_link_for_test(&self) -> bool {
        self.pointer.shown_link_for_test().is_some()
    }

    #[cfg(test)]
    pub(crate) fn apply_for_test(&mut self, updates: Vec<SessionUpdate>, cx: &mut Context<Self>) {
        self.apply(updates, cx);
    }

    fn sprites_at(&mut self, metrics: SpriteMetrics) -> Rc<RefCell<CellSprites>> {
        if let Some(sprites) = &self.sprites
            && sprites.borrow().metrics() == metrics
        {
            return sprites.clone();
        }
        let sprites = Rc::new(RefCell::new(CellSprites::new(metrics)));
        self.sprites = Some(sprites.clone());
        sprites
    }

    /// Called from layout, so a new size reaches the shell before the next frame.
    fn fit(&mut self, layout: PaneLayout, size: TerminalSize, cx: &mut Context<Self>) {
        self.layout = Some(layout);
        if self.session.is_none() && !self.is_starting {
            self.start(size, cx);
            return;
        }
        if let Some(screen) = &mut self.screen {
            screen.set_surface(layout.surface);
        }
        let Some(screen) = self.screen.as_mut().filter(|it| it.size() != size) else {
            return;
        };
        if let Err(error) = screen.resize(size) {
            return log_error("resizing a terminal screen", &error);
        }
        if let (Some(session), Some(client)) = (self.session, &self.client) {
            log_failure(
                "resizing a terminal session",
                client.resize(session, size),
                cx,
            );
        }
        self.search_on(cx);
    }

    /// Whether a paste would reach the session now, its host there to take it.
    pub(crate) fn takes_input(&self) -> bool {
        self.screen.is_some()
            && self.session.is_some()
            && self.client.as_ref().is_some_and(|it| !it.is_closed())
    }

    /// Whether the session's connection took them.
    fn send(&self, bytes: Vec<u8>) -> bool {
        if bytes.is_empty() {
            return true;
        }
        let (Some(client), Some(session)) = (&self.client, self.session) else {
            return false;
        };
        let sent = client.send_input(session, bytes);
        if let Err(error) = &sent {
            log_error("sending input to a terminal session", error);
        }
        sent.is_ok()
    }

    /// Hung up, as `PaneEnd::close` says when.
    fn close_session(&mut self) {
        if let (Some(client), Some(session)) = (&self.client, self.session.take()) {
            self.ending
                .close(self.home.host.as_deref(), client, session);
        }
    }

    fn grid_point(&self, position: Point<Pixels>) -> Option<super::screen::GridPoint> {
        let layout = self.layout?;
        let size = self.screen.as_ref()?.size();
        let x = f32::from(position.x - layout.bounds.origin.x);
        let y = f32::from(position.y - layout.bounds.origin.y);
        Some(cell_at(x, y, layout.insets, layout.cell, size))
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

fn drawn_fonts(
    chosen: &ChosenFont,
    settings: &TerminalSettings,
    window: &Window,
    cx: &mut App,
) -> Rc<TerminalFonts> {
    let installed = window.text_system().all_font_names();
    Rc::new(terminal_fonts(
        chosen,
        &settings.font,
        &installed,
        |family, name| named_face(family, name, cx),
    ))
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
    fn drop(&mut self) {
        self.close_session();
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
        .update(cx, |pane, cx| {
            pane.agent_directory = None;
            pane.open_screen(size, cx);
        })
        .is_err()
    {
        let _closed_or_gone = client.close_session(session).await;
        return SessionEnd::PaneClosed;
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
        let find_bar = self.find_bar(cx);
        let file_drop_target = self.file_drop_target(cx);
        let has_selection = self.screen.as_ref().is_some_and(Screen::has_selection);
        let terminal = div()
            .id("terminal-pane")
            .debug_selector(|| PANE_SELECTOR.to_owned())
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .size_full()
            .bg(pane_element::hsla(self.colors.background)
                .opacity(self.settings.background_opacity))
            .on_key_down(cx.listener(Self::key_down))
            .on_key_up(cx.listener(Self::key_up))
            .on_modifiers_changed(cx.listener(Self::modifiers_changed))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::mouse_down))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(Self::mouse_down),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(Self::mouse_down),
            )
            .on_mouse_move(cx.listener(Self::hover))
            .on_scroll(cx.listener(Self::scroll_wheel))
            // Listened for only with something to copy, or the menu's Copy would
            // not grey and the keys never reach the program.
            .when(has_selection, |terminal| {
                terminal.on_action(cx.listener(|pane, _: &text_field::Copy, _, cx| {
                    pane.copy_selection(cx);
                }))
            })
            .on_action(cx.listener(|pane, _: &text_field::Paste, _, cx| {
                pane.paste_from_clipboard(InputSource::User, cx);
            }))
            .on_action(cx.listener(|pane, _: &text_field::SelectAll, _, cx| {
                if let Some(screen) = &mut pane.screen {
                    screen.select_all();
                    cx.notify();
                }
            }))
            .child(pane_element::grid(cx.entity()));
        // Beside the terminal, not in it, or the keys typed in the bar reach the shell.
        div()
            .key_context(FIND_KEY_CONTEXT)
            .relative()
            .size_full()
            .on_action(cx.listener(|pane, _: &OpenFind, window, cx| pane.open_find(window, cx)))
            .on_action(cx.listener(|pane, _: &FindNext, _, cx| {
                pane.step_find(CycleDirection::Next, cx);
            }))
            .on_action(cx.listener(|pane, _: &FindPrevious, _, cx| {
                pane.step_find(CycleDirection::Previous, cx);
            }))
            .on_action(cx.listener(|pane, _: &CloseFind, window, cx| pane.close_find(window, cx)))
            .child(terminal)
            .children(file_drop_target)
            .children(self.focus_marks.layers())
            .children(find_bar)
    }
}
