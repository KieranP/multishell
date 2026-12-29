//! Paints a pane's grid: backgrounds, images, text, then the cursor.

mod grid_painter;
mod image_painter;

use std::sync::Arc;

use gpui::{
    App, BorderStyle, Bounds, ContentMask, Corners, Hsla, Pixels, Point, RenderImage, Rgba, Window,
    fill, outline, point, px, size,
};
use libghostty_vt::color::Rgb;
use libghostty_vt::render::ImageLayer;
use multishell_core::process_log::log_error;

use self::grid_painter::GridPainter;
use self::image_painter::paint_images;
use super::config::PaddingColor;
use super::cursor_place::{CursorPlace, CursorRect, cursor_rect};
use super::frame::{Frame, FrameCursor, FrameCursorShape};
use super::line_metrics::LineMetrics;
use super::pane_fonts::PaneGlyphs;
use super::pane_layout::PaneLayout;
use super::row_layout::{BackgroundSpan, background_spans};
use super::symbols::{SymbolFontFiles, read_symbol_fonts, runs_into_next};

#[inline]
pub fn hsla(color: Rgb) -> Hsla {
    Rgba {
        r: f32::from(color.r) / 255.0,
        g: f32::from(color.g) / 255.0,
        b: f32::from(color.b) / 255.0,
        a: 1.0,
    }
    .into()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CursorLook {
    BlockUnderText,
    /// The password lock, in place of the cell's text.
    Lock,
    /// A bar or an underline.
    LineOverText,
    Hollow,
}

#[derive(Clone, Copy)]
struct PlacedCursor {
    cursor: FrameCursor,
    rect: CursorRect,
    look: CursorLook,
}

impl PlacedCursor {
    fn new(cursor: FrameCursor, place: CursorPlace, state: &PaintState) -> PlacedCursor {
        let rect = cursor_rect(&cursor, state.layout.cell, place, state.is_focused);
        let look = match cursor.shape {
            FrameCursorShape::Lock => CursorLook::Lock,
            _ if rect.is_hollow => CursorLook::Hollow,
            FrameCursorShape::Block => CursorLook::BlockUnderText,
            _ => CursorLook::LineOverText,
        };
        PlacedCursor { cursor, rect, look }
    }

    fn fill(&self, grid_origin: Point<Pixels>, state: &PaintState, window: &mut Window) {
        let bounds = cursor_bounds(grid_origin, self.rect);
        window.paint_quad(fill(bounds, cursor_color(&self.cursor, state)));
    }

    fn outline(&self, grid_origin: Point<Pixels>, thickness: f32, window: &mut Window) {
        let bounds = cursor_bounds(grid_origin, self.rect);
        let drawn = outline(bounds, hsla(self.cursor.color), BorderStyle::Solid);
        window.paint_quad(drawn.border_widths(px(thickness)));
    }
}

/// What painting needs, read from its pane during layout.
pub struct PaintState {
    pub frame: Frame,
    pub layout: PaneLayout,
    /// Whether a ligature comes apart under the cursor.
    pub breaks_at_cursor: bool,
    /// The font's own advance, which shaping spaces glyphs by.
    pub advance: f32,
    pub faint_opacity: f32,
    pub cursor_opacity: f32,
    pub cell_background_opacity: f32,
    pub padding_color: PaddingColor,
    pub background_image: Option<(Arc<RenderImage>, Vec<Bounds<Pixels>>)>,
    pub is_focused: bool,
    pub font_size: Pixels,
    pub lines: LineMetrics,
    pub glyphs: PaneGlyphs,
}

pub fn paint(state: &PaintState, window: &mut Window, cx: &mut App) {
    let cell = state.layout.cell;
    let grid_origin = grid_origin(state, window);
    let cell_origin = |column: f32, row: f32| grid_origin + cell.offset_of(column, row);
    paint_background_image(state, window);
    paint_images(state, ImageLayer::BelowBackground, grid_origin, window);
    window.paint_layer(|window| {
        for (row_index, row) in state.frame.rows.iter().enumerate() {
            for span in background_spans(row) {
                let origin = cell_origin(f32::from(span.column), row_index as f32);
                let extent = size(px(f32::from(span.width) * cell.width), px(cell.height));
                let cells = Bounds::new(origin, extent);
                let filled = over_padding(cells, &span, row_index, state);
                let color = hsla(span.color).opacity(span.opacity(state.cell_background_opacity));
                window.paint_quad(fill(filled, color));
            }
        }
    });
    paint_images(state, ImageLayer::BelowText, grid_origin, window);
    let cursor_place = CursorPlace::new(state.lines, cell);
    let cursor = state
        .frame
        .cursor
        .map(|cursor| PlacedCursor::new(cursor, cursor_place, state));
    let block = cursor.filter(|it| it.look == CursorLook::BlockUnderText);
    if let Some(block) = &block {
        block.fill(grid_origin, state, window);
    }
    cx.default_global::<SymbolFontFiles>();
    let mut sprites = state.glyphs.sprites.borrow_mut();
    let mut symbols = state.glyphs.symbols.borrow_mut();
    let mut characters = state.glyphs.characters.borrow_mut();
    let mut painter = GridPainter {
        state,
        grid_origin,
        cursor_cell: cursor.map(|it| it.cursor.cell),
        block: block.map(|it| it.cursor),
        sprites: &mut sprites,
        symbols: &mut symbols,
        characters: &mut characters,
        symbol_fonts: cx.global(),
    };
    painter.paint_rows(window, cx);
    if let Some(placed) = cursor.filter(|it| it.look == CursorLook::Lock) {
        painter.paint_password_lock(&placed.cursor, window, cx);
    }
    read_symbol_fonts(symbols.take_unread_fonts(), cx);
    match cursor {
        Some(it) if it.look == CursorLook::LineOverText => it.fill(grid_origin, state, window),
        Some(it) if it.look == CursorLook::Hollow => {
            it.outline(grid_origin, cursor_place.thickness, window);
        }
        _ => {}
    }
    paint_images(state, ImageLayer::AboveText, grid_origin, window);
}

/// On a whole pixel, as a fractional one would round two joined cells apart.
fn grid_origin(state: &PaintState, window: &Window) -> Point<Pixels> {
    window.pixel_snap_point(state.layout.grid_origin())
}

fn cursor_color(cursor: &FrameCursor, state: &PaintState) -> Hsla {
    match state.is_focused {
        true => hsla(cursor.color).opacity(state.cursor_opacity),
        false => hsla(cursor.color),
    }
}

/// Where the cursor is a filled rectangle with nothing drawn in its cell, so
/// that it can be shown and hidden with no paint of the pane.
pub fn plain_cursor(state: &PaintState, window: &Window) -> Option<(Bounds<Pixels>, Hsla)> {
    let cursor = state.frame.cursor?;
    let row = state.frame.rows.get(usize::from(cursor.cell.row))?;
    let column = usize::from(cursor.cell.column);
    let cell = row.cells.get(column)?;
    let place = CursorPlace::new(state.lines, state.layout.cell);
    let placed = PlacedCursor::new(cursor, place, state);
    let is_block = placed.look == CursorLook::BlockUnderText;
    let has_icon_over_it = is_block
        && column
            .checked_sub(1)
            .is_some_and(|before| runs_into_next(row, before));
    let is_plain = (is_block || placed.look == CursorLook::LineOverText)
        && !cursor.is_wide
        && !has_icon_over_it
        && state.frame.images.is_empty()
        && row.is_blank(cell);
    is_plain.then(|| {
        let bounds = cursor_bounds(grid_origin(state, window), placed.rect);
        let seen = bounds.intersect(&state.layout.bounds);
        (seen, cursor_color(&cursor, state))
    })
}

/// Cut at the pane's edges, as one fitted over all of it runs past them.
fn paint_background_image(state: &PaintState, window: &mut Window) {
    let Some((pixels, places)) = &state.background_image else {
        return;
    };
    let pane = ContentMask {
        bounds: state.layout.bounds,
    };
    window.with_content_mask(Some(pane), |window| {
        for place in places {
            let (square, pixels) = (Corners::default(), Arc::clone(pixels));
            if let Err(error) = window.paint_image(*place, *place, square, pixels, 0, false) {
                log_error("painting a terminal's background image", &error);
            }
        }
    });
}

/// Cells along the grid's edge, grown over the padding beside them by `window-padding-color`.
fn over_padding(
    cells: Bounds<Pixels>,
    span: &BackgroundSpan,
    row_index: usize,
    state: &PaintState,
) -> Bounds<Pixels> {
    let rows = &state.frame.rows;
    let Some(row) = rows.get(row_index) else {
        return cells;
    };
    let grows_past_row = match state.padding_color {
        PaddingColor::Background => return cells,
        PaddingColor::Extend => row.extends_over_padding,
        PaddingColor::ExtendAlways => true,
    };
    let pane = state.layout.bounds;
    let (mut start, mut end) = (cells.origin, cells.bottom_right());
    if span.column == 0 {
        start.x = pane.left();
    }
    if usize::from(span.column + span.width) == row.cells.len() {
        end.x = end.x.max(pane.right());
    }
    if row_index == 0 && grows_past_row {
        start.y = pane.top();
    }
    if row_index + 1 == rows.len() && grows_past_row {
        end.y = end.y.max(pane.bottom());
    }
    Bounds::from_corners(start, end)
}

fn cursor_bounds(grid_origin: Point<Pixels>, rect: CursorRect) -> Bounds<Pixels> {
    Bounds::new(
        grid_origin + point(px(rect.x), px(rect.y)),
        size(px(rect.width), px(rect.height)),
    )
}
