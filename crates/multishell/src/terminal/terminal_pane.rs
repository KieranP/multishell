//! One pane: a daemon session, the libghostty screen fed from it, and the
//! keys, mouse and wheel that reach it. `pane_element` paints it.

mod composited_cursor;
mod connection;
mod dropped_files;
mod early_exit;
mod find;
mod focus_marks;
mod fonts;
mod helper_input;
mod keybind_actions;
mod keyboard;
mod named_key;
mod pane_element;
mod pointer;
mod program_clipboard;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::time::Duration;

use gpui::{
    App, AsyncApp, Bounds, Context, EventEmitter, FocusHandle, Focusable, IntoElement, Pixels,
    Point, Render, Size, Subscription, Task, WeakEntity, Window, div, prelude::*, px,
};
use libghostty_vt::terminal::ScrollViewport;
use multishell_core::shared::id::PaneId;
use multishell_core::shared::terminal::{TerminalRules, TerminalSize};
use multishell_daemon::{
    Client, ClientError, RequestFailure, SessionId, SessionLaunch, SessionProgram, SessionSummary,
    SessionUpdate, StateNews, held_memory, terminal_snapshot,
};
use multishell_platform::CompositedRectangle;
use multishell_terminal::active_keybinds::ActiveKeybinds;
use multishell_terminal::cell_sprites::{CellSprites, SpriteMetrics};
use multishell_terminal::config::{KeybindAction, TerminalSettings};
use multishell_terminal::grid_geometry::{GridPoint, cell_at};
use multishell_terminal::loaded_settings::{LoadedSettings, queue_settings_reread};
use multishell_terminal::named_faces::KnownNamedFaces;
use multishell_terminal::pane_layout::{MeasuredFont, PaneLayout};
use multishell_terminal::pane_painter::hsla;
use multishell_terminal::screen::Screen;
use multishell_terminal::shaped_characters::ShapedCharacters;
use multishell_terminal::symbols::{FittedSymbols, SymbolMetrics};
use multishell_terminal::terminal_colors::TerminalColors;
use multishell_terminal::terminal_font::{ChosenFont, TerminalFonts};
use multishell_ui::appearance::Appearance;
use multishell_ui::components::context_menu::has_open_menu;
use multishell_ui::components::text_field;
use multishell_ui::cursor_blink::CursorBlink;
use multishell_ui::installed_families::InstalledFamilies;
use multishell_ui::theme::Theme;

use super::ShellHome;
use super::secure_entry;
use crate::alert_words::{AlertWords, terminal_not_started, too_many_open_files};
use crate::app::log_error;
use crate::debug_tools::LivePane;
use crate::find::hears_find_actions;
use crate::hosts::{self, Hosts};
use crate::workspace_state::WorkspaceState;
use connection::{Connection, OpenedSession};
use find::PaneFind;
pub(crate) use find::{FIND_FIELD_KEY_CONTEXT, FIND_KEY_CONTEXT};
pub(crate) use focus_marks::FocusMarks;
use fonts::{drawn_fonts, saved_font};
pub(crate) use keyboard::InputSource;
use keyboard::KeyboardState;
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
    fn session_program(&self) -> SessionProgram {
        match self {
            RunFirst::Nothing => SessionProgram::Shell,
            RunFirst::Command(words) => SessionProgram::TabCommand(words.clone()),
            RunFirst::Action(script) => SessionProgram::ActionScript(script.clone()),
        }
    }
}

pub(crate) enum TerminalPaneEvent {
    /// Its host could not start its program, in the host's words.
    CouldNotStart(AlertWords),
    ShellCameOrWent,
    /// The program ended, or a key was pressed over the notice of one that
    /// failed at its start: the pane closes.
    Exited,
    /// Its host came back with no such session: the host or its daemon ended since.
    SessionLost,
    /// Its title, directory or state moved, to the summary it carries: a
    /// later update in the batch may have moved it on by the time it is heard.
    Changed(Box<SessionSummary>),
    /// It took the keyboard, from a click or a shortcut.
    Focused,
    /// Text a program could run as it lands, which waits for the user's yes.
    UnsafePaste(String),
    /// What an `all:` keybind did here, which every other pane is to do.
    KeybindForOtherPanes {
        actions: Vec<KeybindAction>,
        source: InputSource,
    },
    /// Its dot moved in a way worth a banner, as it happened.
    News(StateNews),
}

pub(crate) struct TerminalPane {
    /// What the helper and the session's hooks name the pane by.
    id: PaneId,
    home: ShellHome,
    run_first: RunFirst,
    /// The agent `run_first` starts, whose conversation the daemon keeps.
    agent: Option<String>,
    connection: Connection,
    screen: Option<Screen>,
    settings: TerminalSettings,
    colors: TerminalColors,
    chosen_font: ChosenFont,
    fonts: Rc<TerminalFonts>,
    /// Kept between paints, and replaced as the cell's size changes.
    sprites: Option<Rc<RefCell<CellSprites>>>,
    /// Kept as `sprites` is, and replaced as the font changes too.
    symbols: Option<Rc<RefCell<FittedSymbols>>>,
    characters: Rc<RefCell<ShapedCharacters>>,
    /// Kept as `symbols` is.
    measured_font: Option<MeasuredFont>,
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
    is_cursor_drawn_lit: bool,
    composited_cursor: Weak<CompositedRectangle>,
    /// Until an animation on screen shows its next frame.
    image_timer: Option<Task<()>>,
    /// Until a frame held back is drawn whatever its program does.
    frame_hold_timer: Option<Task<()>>,
    /// Until a blinking cursor next changes, while the pane has the keyboard.
    blink_timer: Option<Task<()>>,
    _undrawn_start: Task<()>,
    summary: SessionSummary,
    /// Where the agent at the prompt says it runs, which its mentions are
    /// relative to.
    agent_directory: Option<PathBuf>,
    /// It has the keyboard in a window being looked at, as the daemon was last told.
    is_seen: bool,
    /// It is drawn in a window on screen, as the daemon was last told or assumes.
    is_visible: bool,
    _subscriptions: [Subscription; 9],
}

/// Long enough for a pane in view to be laid out first.
const UNDRAWN_START_DELAY: Duration = Duration::from_millis(100);
/// What a pane started before it is drawn is laid out in until it is shown.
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

impl EventEmitter<TerminalPaneEvent> for TerminalPane {}

#[cfg(test)]
impl TerminalPane {
    pub(crate) fn run_first_for_test(&self) -> &RunFirst {
        &self.run_first
    }

    /// A shell running, with no daemon in the test to run one.
    pub(crate) fn hold_shell_for_test(&mut self, cx: &mut Context<Self>) {
        self.connection = Connection::Opened(OpenedSession {
            client: Client::disconnected_for_test(),
            session: serde_json::from_value(serde_json::json!(1)).unwrap(),
            opened_at: std::time::Instant::now(),
        });
        cx.emit(TerminalPaneEvent::ShellCameOrWent);
    }

    pub(crate) fn is_seen_for_test(&self) -> bool {
        self.is_seen
    }

    pub(crate) fn is_visible_for_test(&self) -> bool {
        self.is_visible
    }

    pub(crate) fn toggle_mouse_reporting_for_test(&mut self, cx: &mut Context<Self>) {
        self.toggle_mouse_reporting();
        cx.notify();
    }

    pub(crate) fn reports_mouse_for_test(&self) -> bool {
        self.reports_mouse()
    }

    pub(crate) fn holds_a_button_for_test(&self) -> bool {
        self.pointer.is_holding_a_button()
    }

    pub(crate) fn show_session_for_test(
        &mut self,
        client: Client,
        session: SessionId,
        size: TerminalSize,
        cx: &mut Context<Self>,
    ) {
        self.connection = Connection::Opened(OpenedSession {
            client,
            session,
            opened_at: cx.background_executor().now(),
        });
        cx.emit(TerminalPaneEvent::ShellCameOrWent);
        self.open_screen(size, cx);
    }

    /// Opens a screen of its own for `output`, no daemon running in the test.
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

    pub(crate) fn shows_link_for_test(&self) -> bool {
        self.pointer.shown_link_for_test().is_some()
    }

    pub(crate) fn apply_for_test(&mut self, updates: Vec<SessionUpdate>, cx: &mut Context<Self>) {
        self.apply(updates, cx);
    }
}

impl TerminalPane {
    /// The session opens at the first layout, so the shell starts at the pane's real
    /// size rather than redrawing its prompt on a resize; one left undrawn at a set size.
    pub(crate) fn new(
        id: PaneId,
        home: ShellHome,
        run_first: RunFirst,
        agent: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = cx.global::<LoadedSettings>().settings.clone();
        let colors = TerminalColors::new(cx.global::<Appearance>().theme, &settings);
        let chosen_font = saved_font(cx);
        let fonts = drawn_fonts(&chosen_font, &settings, cx);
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
            cx.observe_global_in::<KnownNamedFaces>(window, Self::follow_found_fonts),
            cx.observe_global_in::<InstalledFamilies>(window, Self::follow_found_fonts),
            cx.on_release(move |_, cx| {
                pointer::give_up_pointer_hiding(pane, cx);
                secure_entry::follow(pane, false, cx);
            }),
            Self::intercept_keys(window, cx),
        ];
        Self {
            id,
            home,
            run_first,
            agent,
            connection: Connection::NotStarted,
            screen: None,
            settings,
            colors,
            chosen_font,
            fonts,
            sprites: None,
            symbols: None,
            characters: Rc::default(),
            measured_font: None,
            font_size_by_key: None,
            focus_handle,
            layout: None,
            pointer: PointerState::default(),
            mouse_reporting_toggle: None,
            keyboard: KeyboardState::default(),
            find: PaneFind::default(),
            focus_marks: FocusMarks::default(),
            blink: CursorBlink::new(cx.background_executor().now()),
            is_cursor_drawn_lit: true,
            image_timer: None,
            frame_hold_timer: None,
            blink_timer: None,
            composited_cursor: Weak::new(),
            _undrawn_start: Self::start_once_left_undrawn(window, cx),
            summary: SessionSummary::default(),
            agent_directory: None,
            is_seen: false,
            is_visible: true,
            _subscriptions: subscriptions,
        }
    }

    /// A command opened out of sight runs at once, not when its pane is first looked at.
    fn start_once_left_undrawn(window: &Window, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn_in(window, async move |pane, cx| {
            cx.background_executor().timer(UNDRAWN_START_DELAY).await;
            let _pane_gone = pane.update_in(cx, |pane, window, cx| {
                if pane.connection.has_begun() {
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
        cx.notify();
    }

    /// The user's Ghostty file changed: the theme goes back over it, and
    /// the font follows it.
    fn take_settings(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let settings = cx.global::<LoadedSettings>().settings.clone();
        self.colors = TerminalColors::new(cx.global::<Appearance>().theme, &settings);
        self.fonts = drawn_fonts(&self.chosen_font, &settings, cx);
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
            self.blink.relight(cx.background_executor().now());
        } else {
            self.pointer.stop_autoscroll();
        }
        cx.notify();
    }

    /// Called as the pane is drawn. When a timer runs, and why one is kept:
    /// docs/design/terminals/drawing.md, "What a paint costs".
    fn follow_blink(&mut self, is_blinking: bool, is_lit: bool, cx: &mut Context<Self>) {
        self.is_cursor_drawn_lit = is_lit;
        if !is_blinking {
            self.blink_timer = None;
        } else if self.blink_timer.is_none() {
            self.blink_timer = Some(cx.spawn(async move |this, cx| {
                while let Ok(Some(left)) = this.update(cx, Self::left_until_blink) {
                    cx.background_executor().timer(left).await;
                }
            }));
        }
    }

    /// `None` once the cursor is to change by a paint of the pane.
    fn left_until_blink(&mut self, cx: &mut Context<Self>) -> Option<Duration> {
        let now = cx.background_executor().now();
        if self.blink.is_lit(now) == self.is_cursor_drawn_lit {
            return Some(self.blink.until_next_change(now));
        }
        if let Some(cursor) = self.composited_cursor.upgrade() {
            self.is_cursor_drawn_lit = !self.is_cursor_drawn_lit;
            cursor.set_shown(self.is_cursor_drawn_lit);
            return Some(self.blink.until_next_change(now));
        }
        self.blink_timer = None;
        cx.notify();
        None
    }

    /// Called as output or a resize may start or end a hold, on whose program
    /// nothing here depends for its end.
    fn follow_frame_hold(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let left = self.screen.as_mut().and_then(|it| it.frame_hold_left(now));
        self.frame_hold_timer = left.map(|left| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(left).await;
                let _pane_gone = this.update(cx, |pane, cx| {
                    pane.follow_frame_hold(cx);
                    cx.notify();
                });
            })
        });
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
        self.connection.opened().is_some()
    }

    /// A new shell's screen comes a moment after it, and nothing typed reaches it before.
    pub(crate) fn has_shell_with_screen(&self) -> bool {
        self.has_shell() && self.screen.is_some()
    }

    pub(crate) fn live_pane(&self, pane: PaneId) -> Option<LivePane> {
        Some(LivePane {
            pane,
            session: self.connection.opened()?.session,
            is_local: self.home.host.is_none(),
            terminal_memory: self.held_memory(),
        })
    }

    /// Both screens, their scrollback and images.
    fn held_memory(&self) -> Option<u64> {
        held_memory(self.screen.as_ref()?.terminal())
    }

    /// The user's own clear of the pane's state, for a dot they have dealt with.
    pub(crate) fn clear_state(&self, cx: &App) {
        if let Some(opened) = self.connection.opened() {
            let cleared = opened.client.clear_state(opened.session);
            log_failure("clearing a terminal's state", cleared, cx);
        }
    }

    /// A state for the pane as its hook would send it; `None` before the
    /// shell has started, with no session there to take it.
    pub(crate) fn report_state(
        &self,
        report: multishell_daemon::control::SessionStateReport,
    ) -> Option<impl Future<Output = Result<(), multishell_daemon::ClientError>> + use<>> {
        Some(self.connection.opened()?.client.report(report))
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
        if let Some(opened) = self.connection.opened() {
            let sent = opened.client.set_seen(opened.session, self.is_seen);
            log_failure("telling a terminal it is seen", sent, cx);
        }
    }

    /// The workspace says whether the pane is drawn, wherever the keyboard is.
    pub(crate) fn set_visible(&mut self, is_visible: bool, cx: &App) {
        if is_visible != self.is_visible {
            self.is_visible = is_visible;
            if !is_visible {
                self.pointer.stop_autoscroll();
            }
            self.send_visible(cx);
        }
    }

    fn send_visible(&self, cx: &App) {
        if let Some(opened) = self.connection.opened() {
            let sent = opened.client.set_visible(opened.session, self.is_visible);
            log_failure("telling a terminal it is on screen", sent, cx);
        }
    }

    /// For the programs that ask the daemon, which draws nothing itself.
    fn send_colors(&self, cx: &App) {
        if let Some(opened) = self.connection.opened() {
            let sent = opened
                .client
                .set_colors(opened.session, self.colors.told_to_programs());
            log_failure("telling a terminal its colours", sent, cx);
        }
    }

    fn rules(&self) -> TerminalRules {
        self.settings.told_to_programs(self.home.host.is_none())
    }

    fn send_rules(&self, cx: &App) {
        if let Some(opened) = self.connection.opened() {
            let sent = opened.client.set_rules(opened.session, self.rules());
            log_failure("telling a terminal its settings", sent, cx);
        }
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

    pub(super) fn id(&self) -> PaneId {
        self.id
    }

    fn start(&mut self, size: TerminalSize, cx: &mut Context<Self>) {
        self.connection = Connection::Starting;
        let host = self.home.host.clone();
        let pane = self.id;
        let connecting = Hosts::when_connected(host.as_deref(), false, cx);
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
            let Some(mut client) = connecting.await else {
                return;
            };
            let session = loop {
                // Closed while its host was away, so its command is no longer wanted.
                if this.upgrade().is_none() {
                    return;
                }
                let opened = client.open_session(launch.clone()).await;
                if this.upgrade().is_none() {
                    end_shell_of_closed_pane(pane, host.as_deref(), &client, opened, cx);
                    return;
                }
                match opened {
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
            let _pane_gone = this.update(cx, |pane, cx| {
                pane.connection = Connection::Opened(OpenedSession {
                    client: client.clone(),
                    session,
                    opened_at: cx.background_executor().now(),
                });
                cx.emit(TerminalPaneEvent::ShellCameOrWent);
                pane.tell_new_client(cx);
            });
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
                    pane.connection.reconnect(client.clone());
                    pane.tell_new_client(cx);
                });
                if has_pane.is_err() {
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
        let restored = terminal_snapshot::restored(snapshot).and_then(|terminal| {
            let mut screen = Screen::around(terminal, size, &self.settings, &self.colors)?;
            screen.restore_shift_request(terminal_snapshot::shift_request(snapshot));
            Ok(screen)
        });
        match restored {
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
        self.blink.relight(cx.background_executor().now());
    }

    /// A program draws its screen again as its height changes. The pane may be
    /// laid out anew between the two, so the second is of its size by then.
    fn ask_for_redraw(&self, size: TerminalSize, cx: &mut Context<Self>) {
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
                        let asks_again = screen.take_focus_request();
                        asks_for_focus = asks_again || (screen.reports_focus() && !already_asked);
                        if self.settings.scroll_to_bottom.on_output {
                            screen.scroll(ScrollViewport::Bottom);
                        }
                    }
                    if asks_for_focus {
                        self.report_focus();
                    }
                    self.take_clipboard_answer(cx);
                    self.blink.relight(cx.background_executor().now());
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
        self.follow_frame_hold(cx);
        self.search_on(cx);
        cx.notify();
    }

    /// `None` for a font that cannot be measured, asked again at the next draw.
    fn measured_font(&mut self, window: &Window) -> Option<MeasuredFont> {
        let font_size = px(self.font_size());
        let is_measured = self
            .measured_font
            .as_ref()
            .is_some_and(|font| font.is_for(&self.fonts, font_size));
        if !is_measured {
            self.measured_font = MeasuredFont::new(self.fonts.clone(), font_size, window);
        }
        self.measured_font.clone()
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

    fn symbols_at(&mut self, metrics: SymbolMetrics) -> Rc<RefCell<FittedSymbols>> {
        if let Some(symbols) = &self.symbols
            && symbols.borrow().is_for(&self.fonts, metrics)
        {
            return symbols.clone();
        }
        let symbols = FittedSymbols::new(self.fonts.clone(), metrics);
        let symbols = Rc::new(RefCell::new(symbols));
        self.symbols = Some(symbols.clone());
        symbols
    }

    /// Called from layout, so a new size reaches the shell before the next frame.
    fn fit(&mut self, layout: PaneLayout, size: TerminalSize, cx: &mut Context<Self>) {
        self.layout = Some(layout);
        if !self.connection.has_begun() {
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
        self.follow_frame_hold(cx);
        if let Some(opened) = self.connection.opened() {
            let resized = opened.client.resize(opened.session, size);
            log_failure("resizing a terminal session", resized, cx);
        }
        self.search_on(cx);
    }

    /// Whether a paste would reach the session now, its host there to take it.
    pub(crate) fn takes_input(&self) -> bool {
        self.screen.is_some() && (self.connection.opened()).is_some_and(|it| !it.client.is_closed())
    }

    /// Whether the session's connection took them.
    fn send(&self, bytes: Vec<u8>) -> bool {
        if bytes.is_empty() {
            return true;
        }
        let Some(opened) = self.connection.opened() else {
            return false;
        };
        let sent = opened.client.send_input(opened.session, bytes);
        if let Err(error) = &sent {
            log_error("sending input to a terminal session", error);
        }
        sent.is_ok()
    }

    fn grid_point(&self, position: Point<Pixels>) -> Option<GridPoint> {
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
            let _pane_gone = this.update(cx, |pane, cx| {
                cx.emit(match pane.home.host {
                    Some(_) => TerminalPaneEvent::SessionLost,
                    None => TerminalPaneEvent::Exited,
                });
            });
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
        client.let_go_of_session(session);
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
            client.let_go_of_session(session);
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
        let background = match &mut self.screen {
            Some(screen) => screen.background(),
            None => self.colors.background,
        };
        let terminal = div()
            .id("terminal-pane")
            .debug_selector(|| PANE_SELECTOR.to_owned())
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .size_full()
            .bg(hsla(background).opacity(self.settings.background_opacity))
            .on_key_down(cx.listener(Self::key_down))
            .on_key_up(cx.listener(Self::key_up))
            .on_modifiers_changed(cx.listener(Self::modifiers_changed))
            .on_any_mouse_down(cx.listener(Self::mouse_down))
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
                pane.select_all(cx);
                cx.notify();
            }))
            .child(pane_element::grid(cx.entity()));
        // Beside the terminal, not in it, or the keys typed in the bar reach the shell.
        div()
            .key_context(FIND_KEY_CONTEXT)
            .relative()
            .size_full()
            .map(|area| hears_find_actions(area, TerminalPane::open_find, cx))
            .child(terminal)
            .children(file_drop_target)
            .children(self.focus_marks.layers())
            .children(find_bar)
    }
}
