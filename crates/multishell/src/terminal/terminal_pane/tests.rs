mod clicks_in_text;
mod dropped_files;
mod find;
mod helper_input;
mod mouse_settings;
mod pasted_images;
mod program_clipboard;
mod program_keys;

use std::borrow::Cow;
use std::sync::Arc;

use gpui::{
    DevicePixels, FontId, FontMetrics, FontRun, GlyphId, LineLayout, Modifiers, NoopTextSystem,
    PlatformTextSystem, RenderGlyphParams, Size, TestAppContext, TestDispatcher, TextRenderingMode,
    VisualTestContext, WindowHandle, point, px,
};
use multishell_core::store::{StateFile, WorkspaceStore};
use multishell_daemon::{DaemonSetup, LaunchCommand, LinkOpening, connect_in_process};
use tempfile::TempDir;
use tokio::runtime::Runtime;

use super::keyboard::InputSource;
use super::*;
use crate::metrics::{DEFAULT_UI_FONT_SIZE, Metrics};
use crate::platform::{beeps_for_test, default_application_opens_for_test, opened_urls_for_test};
use crate::terminal::config::KeybindAction;
use crate::terminal::link_clicks::{AskedLink, take_asked_links_for_test};
use crate::terminal::unsafe_paste_sheet::{self, UnsafePasteSheet};
use crate::theme::default_theme;
use crate::workspace_state::change;

const NARROW_FAMILY: &str = "Narrow Mono";
const WIDE_FAMILY: &str = "Wide Mono";
const WIDE_FONT: FontId = FontId(2);

/// Two families installed, one with twice the other's advance.
struct TwoFamilies(NoopTextSystem);

impl PlatformTextSystem for TwoFamilies {
    fn add_fonts(&self, fonts: Vec<Cow<'static, [u8]>>) -> gpui::Result<()> {
        self.0.add_fonts(fonts)
    }

    fn all_font_names(&self) -> Vec<String> {
        vec![NARROW_FAMILY.to_owned(), WIDE_FAMILY.to_owned()]
    }

    fn font_id(&self, descriptor: &Font) -> gpui::Result<FontId> {
        if descriptor.family == WIDE_FAMILY {
            return Ok(WIDE_FONT);
        }
        self.0.font_id(descriptor)
    }

    fn font_metrics(&self, font_id: FontId) -> FontMetrics {
        self.0.font_metrics(font_id)
    }

    fn typographic_bounds(&self, font_id: FontId, glyph: GlyphId) -> gpui::Result<Bounds<f32>> {
        self.0.typographic_bounds(font_id, glyph)
    }

    fn advance(&self, font_id: FontId, glyph: GlyphId) -> gpui::Result<Size<f32>> {
        let mut advance = self.0.advance(font_id, glyph)?;
        if font_id == WIDE_FONT {
            advance.width *= 2.0;
        }
        Ok(advance)
    }

    fn glyph_for_char(&self, font_id: FontId, character: char) -> Option<GlyphId> {
        self.0.glyph_for_char(font_id, character)
    }

    fn glyph_raster_bounds(
        &self,
        params: &RenderGlyphParams,
    ) -> gpui::Result<Bounds<DevicePixels>> {
        self.0.glyph_raster_bounds(params)
    }

    fn rasterize_glyph(
        &self,
        params: &RenderGlyphParams,
        bounds: Bounds<DevicePixels>,
    ) -> gpui::Result<(Size<DevicePixels>, Vec<u8>)> {
        self.0.rasterize_glyph(params, bounds)
    }

    fn layout_line(&self, text: &str, font_size: Pixels, runs: &[FontRun]) -> LineLayout {
        self.0.layout_line(text, font_size, runs)
    }

    fn recommended_rendering_mode(&self, font_id: FontId, font_size: Pixels) -> TextRenderingMode {
        self.0.recommended_rendering_mode(font_id, font_size)
    }
}

struct DrawnPane {
    cx: TestAppContext,
    window: WindowHandle<TerminalPane>,
    _state_folder: TempDir,
}

impl DrawnPane {
    fn new(ghostty_config: &str, font: (Option<&str>, f64)) -> DrawnPane {
        let state_folder = tempfile::tempdir().unwrap();
        let config_folder = state_folder.path().join(".config/ghostty");
        std::fs::create_dir_all(&config_folder).unwrap();
        std::fs::write(config_folder.join("config"), ghostty_config).unwrap();
        let state_file = StateFile::new(state_folder.path().join("state.json"));
        let (mut store, _) = WorkspaceStore::restored_from(state_file);
        store.set_terminal_font(font.0, font.1);
        let mut cx = TestAppContext::build_with_text_system(
            TestDispatcher::new(0),
            None,
            Arc::new(TwoFamilies(NoopTextSystem::new())),
        );
        cx.update(|cx| {
            crate::workspace_state::set_store_for_test(store, cx);
            crate::terminal::init_for_test(state_folder.path(), cx);
            cx.set_global(Appearance {
                theme: default_theme(),
                metrics: Metrics::new(DEFAULT_UI_FONT_SIZE),
                ui_font_family: NARROW_FAMILY.into(),
            });
        });
        let window = cx.add_window(|window, cx| {
            TerminalPane::new(
                Uuid::new_v4(),
                ShellHome::default(),
                RunFirst::default(),
                None,
                window,
                cx,
            )
        });
        cx.run_until_parked();
        DrawnPane {
            cx,
            window,
            _state_folder: state_folder,
        }
    }

    fn choose_font(&mut self, family: Option<&str>, points: f64) {
        self.cx
            .update(|cx| change(cx, |store| store.set_terminal_font(family, points)));
        self.cx.run_until_parked();
    }

    fn press(&mut self, action: KeybindAction) {
        self.window
            .update(&mut self.cx, |pane, _, cx| {
                pane.run_keybind(action, InputSource::User, cx)
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    fn cell_width(&mut self) -> f32 {
        self.window
            .update(&mut self.cx, |pane, _, _| pane.layout.unwrap().cell.width)
            .unwrap()
    }

    fn family(&mut self) -> String {
        self.window
            .update(&mut self.cx, |pane, _, _| pane.font.family.to_string())
            .unwrap()
    }
}

struct DaemonSession {
    runtime: Runtime,
    client: Client,
    id: SessionId,
    _home: TempDir,
}

impl DaemonSession {
    fn opened_in(drawn: &mut DrawnPane) -> DaemonSession {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let home = tempfile::tempdir().unwrap();
        let size = TerminalSize {
            columns: 80,
            rows: 24,
            cell_width: 1,
            cell_height: 1,
        };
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
            size,
            environment: vec![("HOME".to_owned(), home.path().display().to_string())],
            agent: None,
            colors: None,
        };
        let (client, id) = runtime.block_on(async {
            let client = connect_in_process(DaemonSetup::default()).await.unwrap();
            let id = client.open_session(launch).await.unwrap();
            (client, id)
        });
        drawn
            .window
            .update(&mut drawn.cx, |pane, _, cx| {
                pane.client = Some(client.clone());
                pane.session = Some(id);
                pane.open_screen(size, cx);
            })
            .unwrap();
        drawn.cx.run_until_parked();
        DaemonSession {
            runtime,
            client,
            id,
            _home: home,
        }
    }

    fn size(&self) -> TerminalSize {
        self.runtime
            .block_on(self.client.attach(self.id))
            .unwrap()
            .size
    }
}

impl DaemonSession {
    /// What `cat`'s pty has echoed, up to `end`.
    fn echoed_through(&self, end: &str) -> String {
        let read = async {
            let mut attachment = self.client.attach(self.id).await.unwrap();
            let mut echoed = String::new();
            while !echoed.contains(end) {
                if let SessionUpdate::Snapshot(bytes) | SessionUpdate::Output(bytes) =
                    attachment.updates.recv().await.unwrap()
                {
                    echoed.push_str(&String::from_utf8_lossy(&bytes));
                }
            }
            echoed
        };
        let limit = std::time::Duration::from_secs(10);
        self.runtime
            .block_on(async { tokio::time::timeout(limit, read).await })
            .unwrap()
    }
}

impl Drop for DaemonSession {
    fn drop(&mut self) {
        let _already_closed = self.runtime.block_on(self.client.shut_down());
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
        crate::app::bind_keys_in(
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

const LINK_LINE: &str = "see https://example.com now";
const LINK_COLUMN: u16 = 6;
const PLAIN_COLUMN: u16 = 1;

struct PointedPane {
    pane: DrawnPane,
    visual: VisualTestContext,
}

impl PointedPane {
    fn printing(output: &str) -> PointedPane {
        let mut pane = DrawnPane::new("", (None, 13.0));
        pane.window
            .update(&mut pane.cx, |pane, window, cx| {
                window.activate_window();
                pane.print_for_test(output, cx);
            })
            .unwrap();
        let visual = VisualTestContext::from_window(pane.window.into(), &pane.cx);
        visual.run_until_parked();
        PointedPane { pane, visual }
    }

    fn print(&mut self, output: &str) {
        let updates = vec![SessionUpdate::Output(output.as_bytes().to_vec())];
        self.pane
            .window
            .update(&mut self.pane.cx, |pane, _, cx| pane.apply(updates, cx))
            .unwrap();
        self.visual.run_until_parked();
    }

    fn focus(&mut self) {
        self.pane
            .window
            .update(&mut self.pane.cx, |pane, window, cx| {
                window.activate_window();
                window.focus(&pane.focus_handle, cx);
            })
            .unwrap();
        self.visual.run_until_parked();
    }

    fn cell(&mut self, column: u16) -> Point<Pixels> {
        let layout = self
            .pane
            .window
            .update(&mut self.pane.cx, |pane, _, _| pane.layout.unwrap())
            .unwrap();
        let across = (f32::from(column) + 0.5) * layout.cell.width;
        let first_row = layout.cell.height / 2.0;
        layout.bounds.origin
            + point(
                px(layout.insets.left + across),
                px(layout.insets.top + first_row),
            )
    }

    fn row_height(&mut self) -> Pixels {
        self.pane
            .window
            .update(&mut self.pane.cx, |pane, _, _| {
                px(pane.layout.unwrap().cell.height)
            })
            .unwrap()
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
            .window
            .update(&mut self.pane.cx, |pane, _, _| {
                let link = pane.pointer.shown_link_for_test();
                link.map(|link| link.cells.iter().map(|cell| cell.column).collect())
            })
            .unwrap()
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

#[test]
fn the_link_key_over_a_link_underlines_it_and_shows_the_hand() {
    let mut pane = PointedPane::printing(LINK_LINE);
    let link_key = pane.link_key();

    pane.hover(LINK_COLUMN, link_key);

    assert_eq!(pane.underlined_columns(), (4..23).collect::<Vec<_>>());
    assert!(pane.shows_hand());
}

#[test]
fn the_hand_goes_when_the_pointer_leaves_the_link_or_the_key_is_let_go() {
    let mut pane = PointedPane::printing(LINK_LINE);
    let link_key = pane.link_key();
    pane.hover(LINK_COLUMN, link_key);
    assert!(pane.shows_hand());

    pane.hover(PLAIN_COLUMN, link_key);
    assert!(!pane.shows_hand());
    assert!(pane.underlined_columns().is_empty());

    pane.hover(LINK_COLUMN, link_key);
    assert!(pane.shows_hand());
    pane.hover(LINK_COLUMN, Modifiers::none());
    assert!(!pane.shows_hand());
    assert!(pane.underlined_columns().is_empty());
}

#[test]
fn text_printed_over_a_link_under_a_still_pointer_takes_the_hand_away() {
    let mut pane = PointedPane::printing(LINK_LINE);
    let link_key = pane.link_key();
    pane.hover(LINK_COLUMN, link_key);
    assert!(pane.shows_hand());

    pane.print("\r\x1b[Kplain text now");

    assert!(!pane.shows_hand());
}

#[test]
fn no_link_is_shown_in_a_window_not_in_front() {
    let mut pane = PointedPane::printing(LINK_LINE);
    let link_key = pane.link_key();
    pane.hover(LINK_COLUMN, link_key);
    assert!(pane.shows_hand());

    pane.visual.deactivate_window();
    pane.visual.run_until_parked();

    assert!(!pane.shows_hand());
    assert!(pane.underlined_columns().is_empty());
}

#[test]
fn a_click_with_the_link_key_opens_the_link_once() {
    let mut pane = PointedPane::printing(LINK_LINE);
    let link_key = pane.link_key();

    pane.press(LINK_COLUMN, link_key);
    assert!(pane.opened().is_empty());
    pane.release(LINK_COLUMN, link_key);

    assert_eq!(pane.opened(), ["https://example.com/"]);
}

#[test]
fn a_click_without_the_link_key_or_beside_the_link_opens_nothing() {
    let mut pane = PointedPane::printing(LINK_LINE);
    let link_key = pane.link_key();

    pane.press(LINK_COLUMN, Modifiers::none());
    pane.release(LINK_COLUMN, Modifiers::none());
    pane.press(PLAIN_COLUMN, link_key);
    pane.release(PLAIN_COLUMN, link_key);

    assert!(pane.opened().is_empty());
}

#[test]
fn a_drag_over_a_link_selects_and_opens_nothing() {
    let mut pane = PointedPane::printing(LINK_LINE);
    let link_key = pane.link_key();

    pane.press(LINK_COLUMN, link_key);
    let end = pane.cell(LINK_COLUMN + 4);
    pane.visual
        .simulate_mouse_move(end, MouseButton::Left, link_key);
    assert!(!pane.shows_hand());
    pane.release(LINK_COLUMN + 4, link_key);

    assert!(pane.opened().is_empty());
}

#[test]
fn a_press_whose_release_went_unheard_opens_nothing_when_the_pointer_comes_back() {
    let mut pane = PointedPane::printing(LINK_LINE);
    let link_key = pane.link_key();

    pane.press(LINK_COLUMN, link_key);
    pane.hover(LINK_COLUMN, link_key);

    assert!(pane.opened().is_empty());
}

#[test]
fn a_link_opens_over_a_program_holding_the_mouse_with_shift_or_without() {
    let mut pane = PointedPane::printing(LINK_LINE);
    pane.print("\x1b[?1000h");
    let link_key = pane.link_key();
    let with_shift = Modifiers {
        shift: true,
        ..link_key
    };

    pane.hover(LINK_COLUMN, link_key);
    assert!(pane.shows_hand());
    for held in [link_key, with_shift] {
        pane.press(LINK_COLUMN, held);
        pane.release(LINK_COLUMN, held);
    }

    assert_eq!(pane.opened(), ["https://example.com/"; 2]);
}

#[test]
fn a_bare_file_name_is_a_link_only_over_a_program_holding_the_mouse() {
    let mut pane = PointedPane::printing("see a.rs:12, then");

    let in_a_shell = pane.click_link(5);
    pane.print("\x1b[?1000h");
    let over_a_program = pane.click_link(5);

    assert!(in_a_shell.is_empty());
    let links: Vec<&str> = over_a_program.iter().map(|it| it.link.as_str()).collect();
    assert_eq!(links, ["a.rs:12"]);
}

#[test]
fn a_program_holding_the_mouse_never_hears_of_a_click_on_a_link() {
    let mut pane = PointedPane::printing(LINK_LINE);
    let session = DaemonSession::opened_in(&mut pane.pane);
    pane.print(&format!("{LINK_LINE}\x1b[?1002h\x1b[?1006h"));
    let link_key = pane.link_key();

    pane.press(LINK_COLUMN, link_key);
    let dragged_to = pane.cell(LINK_COLUMN + 2);
    pane.visual
        .simulate_mouse_move(dragged_to, MouseButton::Left, link_key);
    pane.release(LINK_COLUMN + 2, link_key);
    pane.press(PLAIN_COLUMN, link_key);
    pane.release(PLAIN_COLUMN, link_key);

    let heard = session.echoed_through("2;1m");
    assert_eq!(heard.matches("[<").count(), 2, "{heard}");
    assert!(pane.opened().is_empty());
}

#[test]
fn a_hyperlink_to_a_web_page_shows_the_hand_and_opens_nothing() {
    let mut pane =
        PointedPane::printing("\x1b]8;;https://evil.example\x1b\\example page\x1b]8;;\x1b\\");
    let link_key = pane.link_key();

    pane.hover(LINK_COLUMN, link_key);
    assert!(pane.shows_hand());
    pane.press(LINK_COLUMN, link_key);
    pane.release(LINK_COLUMN, link_key);

    assert!(pane.opened().is_empty());
    assert_eq!(pane.beeps(), 1);
}

const PATH_LINE: &str = "see ./docs, and /srv/b now";
const FIRST_PATH_COLUMN: u16 = 6;
const SECOND_PATH_COLUMN: u16 = 17;

fn opening_folder(path: &str) -> LinkOpening {
    LinkOpening::DefaultApplication {
        target: PathBuf::from(path),
    }
}

#[test]
fn a_clicked_path_is_looked_for_from_the_directory_the_shell_reports() {
    let mut pane = PointedPane::printing(PATH_LINE);
    let started_in = pane.click_link(FIRST_PATH_COLUMN).remove(0);
    let moved = SessionSummary {
        directory: Some(PathBuf::from("/srv/app")),
        ..SessionSummary::default()
    };
    let updates = vec![SessionUpdate::Changed(moved)];
    pane.pane
        .window
        .update(&mut pane.pane.cx, |pane, _, cx| pane.apply(updates, cx))
        .unwrap();
    let reported = pane.click_link(FIRST_PATH_COLUMN).remove(0);

    let home = pane
        .pane
        .window
        .update(&mut pane.pane.cx, |pane, _, _| pane.home.directory.clone())
        .unwrap();
    assert_eq!(
        (started_in.link.as_str(), started_in.directory),
        ("./docs", home)
    );
    assert_eq!(reported.directory, PathBuf::from("/srv/app"));
}

#[test]
fn a_clicked_folder_opens_once_its_host_has_judged_it() {
    let mut pane = PointedPane::printing(PATH_LINE);

    let asked = pane.click_link(SECOND_PATH_COLUMN).remove(0);
    let while_judged = pane.opened_in_default_application();
    asked.answer.send(opening_folder("/srv/b")).unwrap();

    assert!(while_judged.is_empty());
    assert_eq!(
        pane.opened_in_default_application(),
        [PathBuf::from("/srv/b")]
    );
}

#[test]
fn a_link_answered_after_a_later_click_opens_nothing() {
    let mut pane = PointedPane::printing(PATH_LINE);

    let slow = pane.click_link(FIRST_PATH_COLUMN).remove(0);
    let quick = pane.click_link(SECOND_PATH_COLUMN).remove(0);
    quick.answer.send(opening_folder("/srv/b")).unwrap();
    pane.visual.run_until_parked();
    slow.answer.send(opening_folder("/srv/docs")).unwrap();

    assert_eq!(
        pane.opened_in_default_application(),
        [PathBuf::from("/srv/b")]
    );
}

#[test]
fn a_link_clicked_again_while_it_is_judged_is_asked_once_and_opens_as_the_latest() {
    let mut pane = PointedPane::printing(PATH_LINE);

    let first = pane.click_link(FIRST_PATH_COLUMN).remove(0);
    let other = pane.click_link(SECOND_PATH_COLUMN).remove(0);
    let asked_again = pane.click_link(FIRST_PATH_COLUMN);
    first.answer.send(opening_folder("/srv/docs")).unwrap();
    other.answer.send(opening_folder("/srv/b")).unwrap();

    assert!(asked_again.is_empty());
    assert_eq!(
        pane.opened_in_default_application(),
        [PathBuf::from("/srv/docs")]
    );
}

#[test]
fn a_web_link_clicked_while_a_path_is_judged_leaves_the_path_unopened() {
    let mut pane = PointedPane::printing("see ./docs and https://example.com now");

    let slow = pane.click_link(FIRST_PATH_COLUMN).remove(0);
    pane.click_link(SECOND_PATH_COLUMN);
    slow.answer.send(opening_folder("/srv/docs")).unwrap();

    assert_eq!(pane.opened(), ["https://example.com/"]);
    assert!(pane.opened_in_default_application().is_empty());
}

#[test]
fn a_folder_on_another_host_opens_nothing_here() {
    let mut pane = PointedPane::printing(PATH_LINE);
    pane.pane
        .window
        .update(&mut pane.pane.cx, |pane, _, _| {
            pane.home.host = Some("box".to_owned());
        })
        .unwrap();

    let asked = pane.click_link(FIRST_PATH_COLUMN).remove(0);
    asked.answer.send(opening_folder("/srv/docs")).unwrap();

    assert!(pane.opened_in_default_application().is_empty());
    assert_eq!(pane.beeps(), 1);
}

#[test]
fn a_link_its_host_refuses_beeps_unless_another_was_clicked_since() {
    let mut pane = PointedPane::printing(PATH_LINE);

    let overtaken = pane.click_link(FIRST_PATH_COLUMN).remove(0);
    let latest = pane.click_link(SECOND_PATH_COLUMN).remove(0);
    overtaken.answer.send(LinkOpening::Refused).unwrap();
    let after_overtaken = pane.beeps();
    latest.answer.send(LinkOpening::Refused).unwrap();

    assert_eq!((after_overtaken, pane.beeps()), (0, 1));
}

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
fn a_hyperlink_to_a_file_is_asked_of_the_host_by_its_target() {
    let mut pane = PointedPane::printing("\x1b]8;;file:///srv/a.rs\x1b\\see docs\x1b]8;;\x1b\\");

    let asked = pane.click_link(FIRST_PATH_COLUMN);

    let links: Vec<&str> = asked.iter().map(|it| it.link.as_str()).collect();
    assert_eq!(links, ["file:///srv/a.rs"]);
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
