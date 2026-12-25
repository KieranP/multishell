//! Paints a frame's characters and the lines through them.

use gpui::{
    App, Bounds, Font, FontId, GlyphId, Hsla, Pixels, Point, TransformationMatrix, Window, fill,
    point, px, size,
};
use libghostty_vt::color::Rgb;
use libghostty_vt::style::Underline;
use multishell_core::process_log::log_error;

use super::{PaintState, hsla};
use crate::cell_sprites::{CellSprites, Drawing, PixelBox, Sprite, SpriteKind};
use crate::frame::{FrameCell, FrameCursor, FrameRow};
use crate::grid_geometry::{CellMetrics, GridCell};
use crate::row_layout::{glyph_cells, is_one_cell, sprite_cells, text_spans};
use crate::row_lines::{LineKind, LineSpan, lines_over_text, lines_under_text, straight_lines};
use crate::shaped_characters::{ShapedCharacters, shaped};
use crate::symbols::{
    EmojiBox, EmojiCell, EmojiPlace, FittedSymbols, SymbolCell, SymbolFontFiles, cells_free,
};

/// Has CoreText draw the character before it from the emoji font. GPUI ignores
/// it on Linux, and cannot be given an emoji font there: it refuses one.
const EMOJI_SELECTOR: char = '\u{fe0f}';

pub(super) struct GridPainter<'a> {
    pub(super) state: &'a PaintState,
    /// On a whole device pixel.
    pub(super) grid_origin: Point<Pixels>,
    /// The cursor's, whatever its shape.
    pub(super) cursor_cell: Option<GridCell>,
    /// A filled block cursor, which what is over it is drawn in contrast to.
    pub(super) block: Option<FrameCursor>,
    pub(super) sprites: &'a mut CellSprites,
    pub(super) symbols: &'a mut FittedSymbols,
    pub(super) characters: &'a mut ShapedCharacters,
    pub(super) symbol_fonts: &'a SymbolFontFiles,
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
            .filter(|cell| cell.row == row_index && state.breaks_at_cursor)
            .map(|cell| cell.column);
        for span in text_spans(row, cursor_column, |text| {
            mapped_font(state, text, window).is_some()
        }) {
            let cell = GridCell {
                column: span.column,
                row: row_index,
            };
            let look = &row.cells[span.cell];
            let text = row.text_in(&span.text);
            let mapped = mapped_font(state, text, window);
            let font = mapped.unwrap_or_else(|| &state.fonts.faces.of(look.bold, look.italic).font);
            if mapped.is_none() && state.fonts.puts_emoji_before(font, text) {
                let emoji = format!("{text}{EMOJI_SELECTOR}");
                self.paint_text(row, cell, &emoji, font, inks(look), window);
                continue;
            }
            if let Some(symbol) = SymbolCell::new(text, row, span.cell)
                && let Some(sprite) =
                    self.symbols
                        .sprite(symbol, self.symbol_fonts, |font, character| {
                            is_in_font(state, font, character, window)
                        })
            {
                let place = cell_pixels(state.layout.cell, cell);
                let color = inks(look).at(span.column);
                paint_drawing(sprite, self.grid_origin, place, color, state, window, cx);
                continue;
            }
            self.paint_text(row, cell, text, font, inks(look), window);
        }
        let drawn_here: Vec<(usize, char)> =
            sprite_cells(row, |text| mapped_font(state, text, window).is_some()).collect();
        for (index, character) in drawn_here {
            let cell = GridCell {
                column: index as u16,
                row: row_index,
            };
            let color = inks(&row.cells[index]).at(cell.column);
            self.paint_sprite(SpriteKind::Character(character), cell, color, window, cx);
        }
    }

    /// Each glyph goes to its character's cell, from `first` on, as in Ghostty; GPUI's
    /// line painting spaces by the font's advance, drifting off whole-pixel cells.
    fn paint_text(
        &mut self,
        row: &FrameRow,
        first: GridCell,
        text: &str,
        font: &Font,
        inks: SpanInks,
        window: &mut Window,
    ) {
        let state = self.state;
        let cell = state.layout.cell;
        let font_size = state.font_size;
        let layout = if is_one_cell(text) {
            self.characters.shaped(text, font, font_size, window)
        } else {
            shaped(text, font, font_size, window)
        };
        let row_top = px(f32::from(first.row) * cell.height);
        let row_origin = self.grid_origin + point(px(0.0), row_top);
        let first_x = f32::from(first.column) * cell.width;
        let cell_of = glyph_cells(text);
        for shaped_run in &layout.runs {
            let font_id = shaped_run.font_id;
            for glyph in shaped_run.glyphs.iter() {
                let cells_from_first = cell_of(glyph.index);
                let column = first.column + cells_from_first;
                let cells_in = f32::from(cells_from_first);
                let offset = f32::from(glyph.position.x) - cells_in * state.advance;
                let cell_origin = row_origin
                    + point(
                        px(first_x + cells_in * cell.width + offset),
                        glyph.position.y,
                    );
                let origin = cell_origin + point(px(cell.glyph_inset), px(cell.baseline));
                let painted = if !glyph.is_emoji {
                    window.paint_glyph(origin, font_id, glyph.id, font_size, inks.at(column))
                } else if let Some(place) = self.emoji_place(row, column, font_id, glyph.id, window)
                {
                    let origin = cell_origin + point(px(place.left), px(place.baseline));
                    window.paint_emoji(origin, font_id, glyph.id, px(place.font_size))
                } else {
                    window.paint_emoji(origin, font_id, glyph.id, font_size)
                };
                if let Err(error) = painted {
                    log_error("painting terminal text", &error);
                }
            }
        }
    }

    fn emoji_place(
        &mut self,
        row: &FrameRow,
        column: u16,
        font: FontId,
        glyph: GlyphId,
        window: &Window,
    ) -> Option<EmojiPlace> {
        let index = usize::from(column);
        let text = row.cell_text(row.cells.get(index)?);
        let cells = cells_free(row, index, text.chars().next()?);
        let emoji = EmojiCell { font, glyph, cells };
        self.symbols.emoji_place(emoji, || {
            EmojiBox::measured(text, font, window.text_system())
        })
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
                let cell = GridCell {
                    column,
                    row: row_index,
                };
                self.paint_sprite(pattern, cell, color, window, cx);
            }
            return;
        }
        let cell = GridCell {
            column: span.column,
            row: row_index,
        };
        let place = cell_pixels(self.state.layout.cell, cell);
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

    pub(super) fn paint_password_lock(&self, cursor: &FrameCursor, window: &mut Window, cx: &App) {
        let Some(lock) = self.symbols.password_lock() else {
            return;
        };
        let state = self.state;
        let cell = GridCell {
            column: cursor.column,
            row: cursor.row,
        };
        let place = cell_pixels(state.layout.cell, cell);
        let color = hsla(cursor.color);
        paint_drawing(&lock, self.grid_origin, place, color, state, window, cx);
    }

    fn paint_sprite(
        &mut self,
        kind: SpriteKind,
        cell: GridCell,
        color: Hsla,
        window: &mut Window,
        cx: &App,
    ) {
        let state = self.state;
        let place = cell_pixels(state.layout.cell, cell);
        let sprite = self.sprites.sprite(kind);
        paint_drawing(sprite, self.grid_origin, place, color, state, window, cx);
    }
}

/// A cell's left and top in device pixels from the grid's.
fn cell_pixels(metrics: CellMetrics, cell: GridCell) -> (i32, i32) {
    (
        i32::from(cell.column) * metrics.width_pixels() as i32,
        i32::from(cell.row) * metrics.height_pixels() as i32,
    )
}

fn paint_drawing(
    sprite: &Sprite,
    grid_origin: Point<Pixels>,
    place: (i32, i32),
    color: Hsla,
    state: &PaintState,
    window: &mut Window,
    cx: &App,
) {
    let cell = state.layout.cell;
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
            let painted = window.paint_svg(bounds, name, Some(svg.as_bytes()), unmoved, color, cx);
            if let Err(error) = painted {
                log_error("painting a character the app draws", &error);
            }
        }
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
    let font = &state.fonts.mapped(text)?.font;
    let character = text.chars().next()?;
    is_in_font(state, font, character, window).then_some(font)
}

fn is_in_font(state: &PaintState, font: &Font, character: char, window: &Window) -> bool {
    let text_system = window.text_system();
    let font_id = text_system.resolve_font(font);
    text_system
        .advance(font_id, state.font_size, character)
        .is_ok()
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
