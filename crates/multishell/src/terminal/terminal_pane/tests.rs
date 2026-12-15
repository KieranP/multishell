use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    DevicePixels, FontId, FontMetrics, FontRun, GlyphId, LineLayout, Modifiers, NoopTextSystem,
    PlatformTextSystem, RenderGlyphParams, Size, TestAppContext, TestDispatcher, TextRenderingMode,
    VisualTestContext, WindowHandle, point, px,
};
use multishell_core::store::{StateFile, WorkspaceStore};
use multishell_daemon::{DaemonSetup, LaunchCommand, connect_in_process};
use tempfile::TempDir;
use tokio::runtime::Runtime;

use super::*;
use crate::metrics::{DEFAULT_UI_FONT_SIZE, Metrics};
use crate::platform::opened_urls_for_test;
use crate::terminal::config::KeybindAction;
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
            TerminalPane::new(Uuid::new_v4(), ShellHome::default(), None, None, window, cx)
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
            .update(&mut self.cx, |pane, _, cx| pane.run_keybind(action, cx))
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
            shell: None,
            directory: home.path().to_path_buf(),
            size,
            environment: vec![("HOME".to_owned(), home.path().display().to_string())],
            agent: None,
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
fn a_program_holding_the_mouse_gives_a_link_up_to_shift_alone() {
    let mut pane = PointedPane::printing(LINK_LINE);
    pane.print("\x1b[?1000h");
    let link_key = pane.link_key();
    let with_shift = Modifiers {
        shift: true,
        ..link_key
    };

    pane.press(LINK_COLUMN, link_key);
    pane.release(LINK_COLUMN, link_key);
    assert!(pane.opened().is_empty());
    pane.press(LINK_COLUMN, with_shift);
    pane.release(LINK_COLUMN, with_shift);

    assert_eq!(pane.opened(), ["https://example.com/"]);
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
}
