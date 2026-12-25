//! Paints a pane's grid: backgrounds, images, text, then the cursor.

mod grid_painter;
mod image_painter;

use std::cell::RefCell;
use std::rc::Rc;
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
use super::cell_sprites::CellSprites;
use super::config::PaddingColor;
use super::cursor_place::{CursorPlace, CursorRect, cursor_rect};
use super::frame::{Frame, FrameCursor, FrameCursorShape};
use super::grid_geometry::GridCell;
use super::line_metrics::LineMetrics;
use super::pane_layout::PaneLayout;
use super::row_layout::{BackgroundSpan, background_spans};
use super::shaped_characters::ShapedCharacters;
use super::symbols::{FittedSymbols, SymbolFontFiles, read_symbol_fonts, runs_into_next};
use super::terminal_font::TerminalFonts;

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

/// What painting needs, read from its pane during layout.
pub struct PaintState {
    pub frame: Frame,
    pub layout: PaneLayout,
    pub fonts: Rc<TerminalFonts>,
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
    pub sprites: Rc<RefCell<CellSprites>>,
    pub symbols: Rc<RefCell<FittedSymbols>>,
    pub characters: Rc<RefCell<ShapedCharacters>>,
}

pub fn paint(state: &PaintState, window: &mut Window, cx: &mut App) {
    let cell = state.layout.cell;
    let grid_origin = grid_origin(state, window);
    let cell_origin =
        |column: f32, row: f32| grid_origin + point(px(column * cell.width), px(row * cell.height));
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
    let cursor = state.frame.cursor.map(|cursor| {
        let rect = cursor_rect(&cursor, cell, cursor_place, state.is_focused);
        (cursor, rect)
    });
    let is_lock = cursor.is_some_and(|(cursor, _)| cursor.shape == FrameCursorShape::Lock);
    let filled_block =
        cursor.filter(|(cursor, rect)| cursor.shape == FrameCursorShape::Block && !rect.is_hollow);
    if let Some((cursor, rect)) = filled_block {
        window.paint_quad(fill(
            cursor_bounds(grid_origin, rect),
            cursor_color(&cursor, state),
        ));
    }
    cx.default_global::<SymbolFontFiles>();
    let mut sprites = state.sprites.borrow_mut();
    let mut symbols = state.symbols.borrow_mut();
    let mut characters = state.characters.borrow_mut();
    let mut painter = GridPainter {
        state,
        grid_origin,
        cursor_cell: cursor.map(|(cursor, _)| GridCell {
            column: cursor.column,
            row: cursor.row,
        }),
        block: filled_block.map(|(cursor, _)| cursor),
        sprites: &mut sprites,
        symbols: &mut symbols,
        characters: &mut characters,
        symbol_fonts: cx.global(),
    };
    painter.paint_rows(window, cx);
    if let Some((cursor, _)) = cursor.filter(|_| is_lock) {
        painter.paint_password_lock(&cursor, window, cx);
    }
    read_symbol_fonts(symbols.take_unread_fonts(), cx);
    if let Some((cursor, rect)) = cursor
        && !rect.is_hollow
        && !is_lock
        && filled_block.is_none()
    {
        window.paint_quad(fill(
            cursor_bounds(grid_origin, rect),
            cursor_color(&cursor, state),
        ));
    }
    if let Some((cursor, rect)) = cursor
        && rect.is_hollow
    {
        window.paint_quad(
            outline(
                cursor_bounds(grid_origin, rect),
                hsla(cursor.color),
                BorderStyle::Solid,
            )
            .border_widths(px(cursor_place.thickness)),
        );
    }
    paint_images(state, ImageLayer::AboveText, grid_origin, window);
}

/// On a whole pixel, as a fractional one would round two joined cells apart.
fn grid_origin(state: &PaintState, window: &Window) -> Point<Pixels> {
    let PaneLayout { bounds, insets, .. } = &state.layout;
    window.pixel_snap_point(bounds.origin + point(px(insets.left), px(insets.top)))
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
    let row = state.frame.rows.get(usize::from(cursor.row))?;
    let column = usize::from(cursor.column);
    let cell = row.cells.get(column)?;
    let has_icon_over_it = cursor.shape == FrameCursorShape::Block
        && column
            .checked_sub(1)
            .is_some_and(|before| runs_into_next(row, before));
    let is_plain = cursor.shape != FrameCursorShape::Lock
        && !cursor.is_wide
        && !has_icon_over_it
        && state.frame.images.is_empty()
        && row.is_blank(cell);
    let place = CursorPlace::new(state.lines, state.layout.cell);
    let rect = cursor_rect(&cursor, state.layout.cell, place, state.is_focused);
    let bounds = cursor_bounds(grid_origin(state, window), rect);
    (is_plain && !rect.is_hollow).then(|| {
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
    let row = &rows[row_index];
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
