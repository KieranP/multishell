//! Paints a frame's characters and the lines through them.

use gpui::{
    App, Bounds, Font, Hsla, Pixels, Point, TextRun, TransformationMatrix, Window, fill, point, px,
    size,
};
use libghostty_vt::color::Rgb;
use libghostty_vt::style::Underline;

use super::{PaintState, hsla};
use crate::app::log_error;
use crate::terminal::cell_sprites::{CellSprites, Drawing, PixelBox, SpriteKind};
use crate::terminal::frame::{FrameCell, FrameCursor, FrameRow};
use crate::terminal::grid_geometry::CellMetrics;
use crate::terminal::row_layout::{TextSpan, glyph_cell, sprite_cells, text_spans};
use crate::terminal::row_lines::{
    LineKind, LineSpan, lines_over_text, lines_under_text, straight_lines,
};

pub(super) struct GridPainter<'a> {
    pub(super) state: &'a PaintState,
    /// On a whole device pixel.
    pub(super) grid_origin: Point<Pixels>,
    /// The row and column of the cursor, whatever its shape.
    pub(super) cursor_cell: Option<(u16, u16)>,
    /// A filled block cursor, which what is over it is drawn in contrast to.
    pub(super) block: Option<FrameCursor>,
    pub(super) sprites: &'a mut CellSprites,
}

impl GridPainter<'_> {
    /// A layer for each depth: GPUI then places a whole screen at once, where
    /// it would compare each glyph with all painted before it.
    pub(super) fn paint_rows(&mut self, window: &mut Window, cx: &App) {
        let rows = || (0..).zip(&self.state.frame.rows);
        window.paint_layer(|window| {
            for (row_index, row) in rows() {
                self.paint_lines(row_index, lines_under_text(row), window, cx);
            }
        });
        window.paint_layer(|window| {
            for (row_index, row) in rows() {
                self.paint_characters(row_index, row, window, cx);
            }
        });
        window.paint_layer(|window| {
            for (row_index, row) in rows() {
                self.paint_lines(row_index, lines_over_text(row), window, cx);
            }
        });
    }

    fn block_in(&self, row_index: u16) -> Option<FrameCursor> {
        self.block.filter(|cursor| cursor.row == row_index)
    }

    fn paint_lines(&mut self, row_index: u16, spans: Vec<LineSpan>, window: &mut Window, cx: &App) {
        let faint_opacity = self.state.faint_opacity;
        for span in spans {
            let color = tinted(span.color, span.is_faint, faint_opacity);
            let Some(cursor) = self.block_in(row_index) else {
                self.paint_line(row_index, &span, color, window, cx);
                continue;
            };
            let end = cursor.column + if cursor.is_wide { 2 } else { 1 };
            let [under_cursor, before, after] = span.split_by(cursor.column..end);
            let contrasting = tinted(cursor.text_color, span.is_faint, faint_opacity);
            self.paint_line(row_index, &under_cursor, contrasting, window, cx);
            self.paint_line(row_index, &before, color, window, cx);
            self.paint_line(row_index, &after, color, window, cx);
        }
    }

    fn paint_characters(&mut self, row_index: u16, row: &FrameRow, window: &mut Window, cx: &App) {
        let state = self.state;
        let block = self.block_in(row_index);
        let inks = |look: &FrameCell| SpanInks {
            color: tinted(look.foreground, look.faint, state.faint_opacity),
            contrasting: block.map(|cursor| {
                let color = tinted(cursor.text_color, look.faint, state.faint_opacity);
                (cursor.column, color)
            }),
        };
        let cursor_column = self
            .cursor_cell
            .filter(|(row, _)| *row == row_index && state.breaks_at_cursor)
            .map(|(_, column)| column);
        let row_top = px(f32::from(row_index) * state.layout.cell.height);
        let row_origin = self.grid_origin + point(px(0.0), row_top);
        for span in text_spans(row, cursor_column, |text| {
            mapped_font(state, text, window).is_some()
        }) {
            let look = &row.cells[span.cell];
            let font = mapped_font(state, &span.text, window)
                .unwrap_or_else(|| state.fonts.faces.of(look.bold, look.italic));
            paint_span(state, &span, font, inks(look), row_origin, window);
        }
        let drawn_here: Vec<(usize, char)> =
            sprite_cells(row, |text| mapped_font(state, text, window).is_some()).collect();
        for (index, character) in drawn_here {
            let column = index as u16;
            let color = inks(&row.cells[index]).at(column);
            let kind = SpriteKind::Character(character);
            self.paint_sprite(kind, (row_index, column), color, window, cx);
        }
    }

    fn paint_line(
        &mut self,
        row_index: u16,
        span: &LineSpan,
        color: Hsla,
        window: &mut Window,
        cx: &App,
    ) {
        if span.cells == 0 {
            return;
        }
        let pattern = match span.kind {
            LineKind::Underline(Underline::Dotted) => Some(SpriteKind::DottedUnderline),
            LineKind::Underline(Underline::Dashed) => Some(SpriteKind::DashedUnderline),
            LineKind::Underline(Underline::Curly) => Some(SpriteKind::CurlyUnderline),
            _ => None,
        };
        if let Some(pattern) = pattern {
            for column in span.column..span.column + span.cells {
                self.paint_sprite(pattern, (row_index, column), color, window, cx);
            }
            return;
        }
        let place = self.cell_pixels(row_index, span.column);
        let metrics = self.sprites.metrics();
        for (top, thickness) in straight_lines(span.kind, self.state.lines, metrics.height)
            .into_iter()
            .flatten()
        {
            let line = PixelBox {
                left: 0,
                top,
                right: i32::from(span.cells) * metrics.width,
                bottom: top + thickness,
            };
            let bounds = pixel_bounds(self.grid_origin, self.state.layout.cell, line, place);
            window.paint_quad(fill(bounds, color));
        }
    }

    fn paint_sprite(
        &mut self,
        kind: SpriteKind,
        (row_index, column): (u16, u16),
        color: Hsla,
        window: &mut Window,
        cx: &App,
    ) {
        let place = self.cell_pixels(row_index, column);
        let (grid_origin, cell) = (self.grid_origin, self.state.layout.cell);
        let sprite = self.sprites.sprite(kind);
        match &sprite.drawing {
            Drawing::Boxes(boxes) => {
                for (drawn, opacity) in boxes {
                    let bounds = pixel_bounds(grid_origin, cell, *drawn, place);
                    window.paint_quad(fill(bounds, color.opacity(*opacity)));
                }
            }
            Drawing::Mask { svg, area } => {
                let bounds = pixel_bounds(grid_origin, cell, *area, place);
                let unmoved = TransformationMatrix::unit();
                let name = sprite.name.clone();
                let painted =
                    window.paint_svg(bounds, name, Some(svg.as_bytes()), unmoved, color, cx);
                if let Err(error) = painted {
                    log_error("painting a character the app draws", &error);
                }
            }
        }
    }

    /// A cell's left and top in device pixels from the grid's.
    fn cell_pixels(&self, row_index: u16, column: u16) -> (i32, i32) {
        let metrics = self.sprites.metrics();
        (
            i32::from(column) * metrics.width,
            i32::from(row_index) * metrics.height,
        )
    }
}

fn tinted(color: Rgb, is_faint: bool, faint_opacity: f32) -> Hsla {
    let mut color = hsla(color);
    if is_faint {
        color.a *= faint_opacity;
    }
    color
}

/// The font the user maps `text` to, where it has its first character.
fn mapped_font<'a>(state: &'a PaintState, text: &str, window: &Window) -> Option<&'a Font> {
    let font = state.fonts.mapped(text)?;
    let text_system = window.text_system();
    let font_id = text_system.resolve_font(font);
    let character = text.chars().next()?;
    text_system
        .advance(font_id, state.font_size, character)
        .is_ok()
        .then_some(font)
}

/// A span's colour, and the cursor's column with the colour of what is in it.
#[derive(Clone, Copy)]
struct SpanInks {
    color: Hsla,
    contrasting: Option<(u16, Hsla)>,
}

impl SpanInks {
    fn at(self, column: u16) -> Hsla {
        self.contrasting
            .filter(|(cursor_column, _)| *cursor_column == column)
            .map_or(self.color, |(_, color)| color)
    }
}

/// Each glyph goes to its character's cell, as in Ghostty; GPUI's line
/// painting spaces by the font's advance, drifting off whole-pixel cells.
fn paint_span(
    state: &PaintState,
    span: &TextSpan,
    font: &Font,
    inks: SpanInks,
    row_origin: Point<Pixels>,
    window: &mut Window,
) {
    let cell = state.layout.cell;
    let run = TextRun {
        len: span.text.len(),
        font: font.clone(),
        color: inks.color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let font_size = state.font_size;
    let layout = window
        .text_system()
        .layout_line(&span.text, font_size, &[run], None);
    let span_x = f32::from(span.column) * cell.width;
    let baseline_y = cell.baseline;
    for shaped_run in &layout.runs {
        for glyph in shaped_run.glyphs.iter() {
            let cell_in_span = glyph_cell(span, glyph.index);
            let cells_in = f32::from(cell_in_span);
            let offset = f32::from(glyph.position.x) - cells_in * state.advance;
            let origin = row_origin
                + point(
                    px(span_x + cells_in * cell.width + cell.glyph_inset + offset),
                    px(baseline_y) + glyph.position.y,
                );
            let painted = if glyph.is_emoji {
                window.paint_emoji(origin, shaped_run.font_id, glyph.id, font_size)
            } else {
                let color = inks.at(span.column + cell_in_span);
                window.paint_glyph(origin, shaped_run.font_id, glyph.id, font_size, color)
            };
            if let Err(error) = painted {
                log_error("painting terminal text", &error);
            }
        }
    }
}

/// `drawn` moved by `left` and `top` device pixels from the grid's origin, in
/// points.
fn pixel_bounds(
    grid_origin: Point<Pixels>,
    cell: CellMetrics,
    drawn: PixelBox,
    (left, top): (i32, i32),
) -> Bounds<Pixels> {
    let points = |pixels: i32| px(cell.points(pixels));
    Bounds::new(
        grid_origin + point(points(left + drawn.left), points(top + drawn.top)),
        size(
            points(drawn.right - drawn.left),
            points(drawn.bottom - drawn.top),
        ),
    )
}
