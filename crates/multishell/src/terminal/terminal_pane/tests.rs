mod clicks_in_text;
mod composed_text;
mod control_clicks;
mod drawn_cells;
#[cfg(target_os = "macos")]
mod drawn_pixels;
mod dropped_files;
mod find;
mod held_frames;
mod helper_input;
mod key_sequences;
mod keybind_actions;
mod links;
#[cfg(target_os = "macos")]
mod mac_keys;
mod mouse_settings;
#[cfg(target_os = "macos")]
mod paint_timing;
mod pasted_images;
mod program_clipboard;
mod program_keys;
mod reattached_panes;
mod redraws;
mod secure_entry;
mod text_fonts;
mod undrawn_panes;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use gpui::{
    FontId, Modifiers, MouseButton, PlatformTextSystem, ScrollDelta, TestAppContext,
    TestDispatcher, VisualTestContext, WindowHandle, point, px,
};
use multishell_core::store::{StateFile, WorkspaceStore};
use multishell_daemon::LinkOpening;
use multishell_platform::{
    beeps_for_test, default_application_opens_for_test, opened_urls_for_test,
};
use multishell_terminal::config::KeybindAction;
use multishell_test_support::scratch::scratch_dir;
use multishell_ui::metrics::{DEFAULT_UI_FONT_SIZE, Metrics};
use multishell_ui::theme::default_theme;
use tempfile::TempDir;

use super::*;
use crate::find::{HasFindBar, OpenFind};
use crate::terminal::daemon_session_for_test::DaemonSession;
use crate::terminal::link_clicks::{AskedLink, take_asked_links_for_test};
use crate::terminal::unsafe_paste_sheet::{self, UnsafePasteSheet};
use crate::test_support::two_families::{NARROW_FAMILY, TwoFamilies, WIDE_FAMILY, WIDE_FONT};
use crate::workspace_state::change;

fn set_up_app(state_folder: &Path, ghostty_config: &str, font: (Option<&str>, f64), cx: &mut App) {
    let config_folder = state_folder.join(".config/ghostty");
    std::fs::create_dir_all(&config_folder).unwrap();
    std::fs::write(config_folder.join("config"), ghostty_config).unwrap();
    let state_file = StateFile::new(state_folder.join("state.json"));
    let (mut store, _) = WorkspaceStore::restored_from(state_file);
    store.set_terminal_font(font.0, font.1);
    crate::workspace_state::set_store_for_test(store, cx);
    crate::terminal::init_for_test(state_folder, cx);
    cx.set_global(crate::app::control_words());
    cx.set_global(Appearance {
        theme: default_theme(),
        metrics: Metrics::new(DEFAULT_UI_FONT_SIZE),
        ui_font_family: NARROW_FAMILY.into(),
    });
}

fn pane_of_its_own(window: &mut Window, cx: &mut Context<TerminalPane>) -> TerminalPane {
    TerminalPane::new(
        PaneId::new(),
        ShellHome::default(),
        RunFirst::default(),
        None,
        window,
        cx,
    )
}

struct DrawnPane {
    cx: TestAppContext,
    window: WindowHandle<TerminalPane>,
    _state_folder: TempDir,
}

impl DrawnPane {
    fn new(ghostty_config: &str, font: (Option<&str>, f64)) -> DrawnPane {
        let text_system = Arc::new(TwoFamilies::new());
        Self::drawn_by(text_system, ghostty_config, font)
    }

    fn drawn_by(
        text_system: Arc<dyn PlatformTextSystem>,
        ghostty_config: &str,
        font: (Option<&str>, f64),
    ) -> DrawnPane {
        let state_folder = scratch_dir("terminal-pane");
        let mut cx =
            TestAppContext::build_with_text_system(TestDispatcher::new(0), None, text_system);
        cx.update(|cx| set_up_app(state_folder.path(), ghostty_config, font, cx));
        let window = cx.add_window(pane_of_its_own);
        cx.run_until_parked();
        DrawnPane {
            cx,
            window,
            _state_folder: state_folder,
        }
    }

    fn update<Answer>(
        &mut self,
        act: impl FnOnce(&mut TerminalPane, &mut Window, &mut Context<TerminalPane>) -> Answer,
    ) -> Answer {
        self.window.update(&mut self.cx, act).unwrap()
    }

    fn choose_font(&mut self, family: Option<&str>, points: f64) {
        self.cx
            .update(|cx| change(cx, |store| store.set_terminal_font(family, points)));
        self.cx.run_until_parked();
    }

    fn press(&mut self, action: KeybindAction) {
        self.update(|pane, window, cx| pane.run_keybind(action, InputSource::User, window, cx));
        self.cx.run_until_parked();
    }

    fn cell_width(&mut self) -> f32 {
        self.update(|pane, _, _| pane.layout.unwrap().cell.width)
    }

    fn open_another(&mut self) {
        self.window = self.cx.add_window(pane_of_its_own);
        self.cx.run_until_parked();
    }

    fn family(&mut self) -> String {
        self.update(|pane, _, _| pane.fonts.chosen().faces.regular.font.family.to_string())
    }
}

impl DaemonSession {
    fn opened_in(drawn: &mut DrawnPane) -> DaemonSession {
        let session = DaemonSession::open();
        drawn.update(|pane, _, cx| session.show_in(pane, cx));
        drawn.cx.run_until_parked();
        session
    }
}

#[test]
fn a_size_chosen_in_settings_redraws_an_open_pane_and_resizes_its_session() {
    let mut pane = DrawnPane::new("", (None, 13.0));
    let session = DaemonSession::opened_in(&mut pane);
    let before = session.size();

    pane.choose_font(None, 20.0);

    assert_eq!(pane.cell_width(), 12.0);
    let after = session.size();
    assert_eq!((before.cell_width, after.cell_width), (16, 24));
    assert!(after.columns < before.columns, "{before:?} {after:?}");
    assert!(after.rows < before.rows, "{before:?} {after:?}");
}

#[test]
fn a_font_chosen_in_settings_redraws_an_open_pane_and_resizes_its_session() {
    let mut pane = DrawnPane::new("", (Some(NARROW_FAMILY), 20.0));
    let session = DaemonSession::opened_in(&mut pane);
    let before = session.size();

    pane.choose_font(Some(WIDE_FAMILY), 20.0);

    assert_eq!(pane.family(), WIDE_FAMILY);
    let after = session.size();
    assert_eq!((before.cell_width, after.cell_width), (24, 48));
    assert!(after.columns < before.columns, "{before:?} {after:?}");
    assert_eq!(after.rows, before.rows);
}

#[test]
fn a_new_pane_starts_in_the_font_and_size_saved() {
    let mut pane = DrawnPane::new("", (Some(WIDE_FAMILY), 20.0));

    assert_eq!(pane.family(), WIDE_FAMILY);
    assert_eq!(pane.cell_width(), 24.0);
}

#[test]
fn the_font_in_settings_goes_over_the_ghostty_files_and_system_monospace_gives_it_back() {
    let config = format!("font-family = {WIDE_FAMILY}\nfont-size = 30\n");
    let mut pane = DrawnPane::new(&config, (Some(NARROW_FAMILY), 20.0));
    let chosen = (pane.family(), pane.cell_width());

    pane.choose_font(None, 20.0);

    assert_eq!(chosen, (NARROW_FAMILY.to_owned(), 12.0));
    assert_eq!(
        (pane.family(), pane.cell_width()),
        (WIDE_FAMILY.to_owned(), 24.0)
    );
}

#[test]
fn a_pane_resized_by_key_keeps_that_size_through_settings_until_the_reset_key() {
    let mut pane = DrawnPane::new("", (None, 20.0));
    pane.press(KeybindAction::IncreaseFontSize(10.0));

    pane.choose_font(None, 15.0);
    let after_settings = pane.cell_width();
    pane.press(KeybindAction::ResetFontSize);
    let after_reset = pane.cell_width();
    pane.choose_font(None, 20.0);

    assert_eq!((after_settings, after_reset), (18.0, 9.0));
    assert_eq!(pane.cell_width(), 12.0);
}

#[test]
fn an_unsafe_paste_reaches_the_shell_only_once_return_answers_its_question() {
    let mut drawn = DrawnPane::new("", (None, 13.0));
    let session = DaemonSession::opened_in(&mut drawn);
    drawn.cx.update(|cx| {
        multishell_ui::key_binding::bind_keys_in(
            unsafe_paste_sheet::KEY_CONTEXT,
            unsafe_paste_sheet::shortcuts(),
            cx,
        );
    });
    let pane = drawn.window.root(&mut drawn.cx).unwrap();

    for (text, key) in [("refused\nline", "escape"), ("wanted\nline", "enter")] {
        let (sender, asked) = std::sync::mpsc::channel();
        let _asks = drawn.cx.update(|cx| {
            cx.subscribe(&pane, move |_, event: &TerminalPaneEvent, _| {
                if let TerminalPaneEvent::UnsafePaste(text) = event {
                    sender.send(text.clone()).unwrap();
                }
            })
        });
        pane.update(&mut drawn.cx, |pane, cx| {
            assert!(pane.paste(Some(text.to_owned()), cx));
        });
        let asked = asked.try_recv().unwrap();
        let sheet = drawn
            .cx
            .add_window(|window, cx| UnsafePasteSheet::new(asked, &pane, window, cx));
        let mut visual = VisualTestContext::from_window(sheet.into(), &drawn.cx);
        visual.run_until_parked();
        visual.simulate_keystrokes(key);
    }

    let echoed = session.echoed_through("wanted");
    assert!(!echoed.contains("refused"), "{echoed}");
}

const CAN_YOU_SHOW_IMAGES: &str = "\x1b_Gi=31,a=q,f=24,s=1,v=1;AAAA\x1b\\";
/// The daemon's answer as the pty echoes it on its way to `cat`.
const YES: &str = "^[_Gi=31;OK";

#[test]
fn turning_images_off_in_the_ghostty_file_reaches_the_daemon_of_an_open_pane() {
    let mut drawn = DrawnPane::new("", (None, 13.0));
    let session = DaemonSession::opened_in(&mut drawn);
    session.type_text(&format!("{CAN_YOU_SHOW_IMAGES}\n"));
    session.echoed_through(YES);

    drawn.cx.update(|cx| {
        cx.global_mut::<LoadedSettings>()
            .settings
            .image_storage_limit = 0;
    });
    drawn.cx.run_until_parked();
    session.type_text(&format!("\n{CAN_YOU_SHOW_IMAGES}\nasked\n"));
    session.echoed_times(2, "asked");
    session.type_text("answered\n");

    let echoed = session.echoed_times(2, "answered");
    assert_eq!(echoed.matches(YES).count(), 1, "{echoed:?}");
}

const LINK_LINE: &str = "see https://example.com now";
const LINK_COLUMN: u16 = 6;
const PLAIN_COLUMN: u16 = 1;

struct PointedPane {
    pane: DrawnPane,
    visual: VisualTestContext,
}

fn first_row(pane: &mut PointedPane) -> String {
    pane.pane.update(|pane, _, _| {
        let screen = pane.screen.as_mut().unwrap();
        screen.frame().rows[0].text.trim_end().to_owned()
    })
}

impl PointedPane {
    fn printing(output: &str) -> PointedPane {
        Self::showing(DrawnPane::new("", (None, 13.0)), output)
    }

    /// Before its shell is attached.
    fn without_a_screen() -> PointedPane {
        let pane = DrawnPane::new("", (None, 13.0));
        let visual = VisualTestContext::from_window(pane.window.into(), &pane.cx);
        PointedPane { pane, visual }
    }

    fn showing(mut pane: DrawnPane, output: &str) -> PointedPane {
        pane.update(|pane, window, cx| {
            window.activate_window();
            pane.print_for_test(output, cx);
        });
        let visual = VisualTestContext::from_window(pane.window.into(), &pane.cx);
        visual.run_until_parked();
        PointedPane { pane, visual }
    }

    fn print(&mut self, output: &str) {
        let updates = vec![SessionUpdate::Output(output.as_bytes().to_vec())];
        self.pane.update(|pane, _, cx| pane.apply(updates, cx));
        self.visual.run_until_parked();
    }

    fn focus(&mut self) {
        self.pane.update(|pane, window, cx| {
            window.activate_window();
            window.focus(&pane.focus_handle, cx);
        });
        self.visual.run_until_parked();
    }

    fn cell(&mut self, column: u16) -> Point<Pixels> {
        let layout = self.pane.update(|pane, _, _| pane.layout.unwrap());
        let across = (f32::from(column) + 0.5) * layout.cell.width;
        let first_row = layout.cell.height / 2.0;
        layout.grid_origin() + point(px(across), px(first_row))
    }

    fn row_height(&mut self) -> Pixels {
        self.pane
            .update(|pane, _, _| px(pane.layout.unwrap().cell.height))
    }

    fn link_key(&mut self) -> Modifiers {
        self.visual.update(|_, cx| Modifiers::secondary_key(cx))
    }

    fn hover(&mut self, column: u16, held: Modifiers) {
        let position = self.cell(column);
        self.visual.simulate_mouse_move(position, None, held);
    }

    fn press(&mut self, column: u16, held: Modifiers) {
        let position = self.cell(column);
        self.visual
            .simulate_mouse_down(position, MouseButton::Left, held);
    }

    fn release(&mut self, column: u16, held: Modifiers) {
        let position = self.cell(column);
        self.visual
            .simulate_mouse_up(position, MouseButton::Left, held);
    }

    fn shows_hand(&mut self) -> bool {
        let state = self.pane.cx.read(|cx| cx.debug_state());
        state["windows"][0]["cursor_style"] == "PointingHand"
    }

    fn underlined_columns(&mut self) -> Vec<u16> {
        self.pane
            .update(|pane, _, _| {
                let link = pane.pointer.shown_link_for_test();
                link.map(|link| link.cells.iter().map(|cell| cell.column).collect())
            })
            .unwrap_or_default()
    }

    fn opened(&mut self) -> Vec<String> {
        self.pane.cx.read(opened_urls_for_test)
    }

    fn click_link(&mut self, column: u16) -> Vec<AskedLink> {
        let link_key = self.link_key();
        self.press(column, link_key);
        self.release(column, link_key);
        self.pane.cx.update(take_asked_links_for_test)
    }

    fn beeps(&mut self) -> usize {
        self.visual.run_until_parked();
        self.pane.cx.read(beeps_for_test)
    }

    fn opened_in_default_application(&mut self) -> Vec<PathBuf> {
        self.visual.run_until_parked();
        self.pane.cx.read(default_application_opens_for_test)
    }
}
