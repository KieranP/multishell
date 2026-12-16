//! Lays the grid out, resizing the session to fit, and paints backgrounds,
//! text, the cursor, then what an input method is composing.

use std::time::Instant;

use gpui::{
    App, BorderStyle, Bounds, CursorStyle, DispatchPhase, ElementInputHandler, Entity, Font,
    FontStyle, FontWeight, Hitbox, HitboxBehavior, Hsla, MouseMoveEvent, MouseUpEvent, Pixels,
    Point, Rgba, TextAlign, TextRun, TransformationMatrix, Window, canvas, fill, outline, point,
    prelude::*, px, size,
};
use libghostty_vt::color::Rgb;
use libghostty_vt::style::Underline;

use super::{PaneLayout, TerminalPane};
use crate::app::log_error;
use crate::icons::Icon;
use crate::terminal::cursor_blink::shows_cursor;
use crate::terminal::frame::{Frame, FrameCell, FrameCursorShape};
use crate::terminal::grid_geometry::{
    CellMetrics, FaceMetrics, GridInsets, grid_size, surface_size,
};
use crate::terminal::links::underline;
use crate::terminal::row_layout::{
    CursorRect, TextSpan, background_spans, cursor_rect, glyph_cell, text_spans,
};
use crate::terminal::screen::show_highlights;

/// Ghostty's bar and underline cursors and its text lines are the font's
/// underline thickness, one point for the fonts this app draws with.
const LINE_THICKNESS: f32 = 1.0;

pub(super) fn hsla(color: Rgb) -> Hsla {
    Rgba {
        r: f32::from(color.r) / 255.0,
        g: f32::from(color.g) / 255.0,
        b: f32::from(color.b) / 255.0,
        a: 1.0,
    }
    .into()
}

/// What painting needs, read from the pane during layout.
struct PaintState {
    frame: Frame,
    layout: PaneLayout,
    font: Font,
    /// The font's own advance, which shaping spaces glyphs by.
    advance: f32,
    faint_opacity: f32,
    is_focused: bool,
    font_size: Pixels,
    preedit: Option<Preedit>,
}

/// Text an input method is composing, drawn from the cursor's cell.
struct Preedit {
    text: String,
    column: u16,
    row: u16,
    foreground: Rgb,
    background: Rgb,
}

pub(super) fn grid(pane: Entity<TerminalPane>) -> impl IntoElement {
    let painted = pane.clone();
    canvas(
        move |bounds, window, cx| {
            let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
            (hitbox, prepaint(&pane, bounds, window, cx))
        },
        move |bounds, (hitbox, state), window, cx| {
            listen(&painted, bounds, window, cx);
            if let Some(mut state) = state {
                show_link(&painted, &hitbox, &mut state.frame, window, cx);
                paint(&state, window, cx);
            }
        },
    )
    .size_full()
}

/// Typed text comes through the input handler. A drag or release of a
/// button pressed on the pane is the pane's wherever the pointer has gone.
fn listen(pane: &Entity<TerminalPane>, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let focus_handle = pane.read(cx).focus_handle.clone();
    window.handle_input(
        &focus_handle,
        ElementInputHandler::new(bounds, pane.clone()),
        cx,
    );
    let dragged = pane.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase == DispatchPhase::Bubble {
            dragged.update(cx, |pane, cx| {
                pane.drag(event, cx);
                pane.follow_link(event.position, event.modifiers, cx);
            });
        }
    });
    let released = pane.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Bubble {
            released.update(cx, |pane, cx| pane.mouse_up(event, cx));
        }
    });
}

/// GPUI calls nothing hovered while the last input was typing, just when Cmd
/// is held over printed text; its scroll test asks only what is on top.
fn show_link(
    pane: &Entity<TerminalPane>,
    hitbox: &Hitbox,
    frame: &mut Frame,
    window: &mut Window,
    cx: &mut App,
) {
    let is_hovered = hitbox.should_handle_scroll(window);
    let held = window.modifiers();
    let (link, pointer) = pane.update(cx, |pane, cx| {
        let link = pane.link_to_show(is_hovered, window, cx);
        (link, pane.pointer_to_show(held))
    });
    window.set_cursor_style(pointer, hitbox);
    if let Some(link) = link {
        underline(frame, &link.cells);
        window.set_cursor_style(CursorStyle::PointingHand, hitbox);
    }
}

fn prepaint(
    pane: &Entity<TerminalPane>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> Option<PaintState> {
    pane.update(cx, |pane, cx| {
        let font_size = px(pane.font_size());
        let scale = window.scale_factor();
        let text_system = window.text_system();
        let font_id = text_system.resolve_font(&pane.font);
        let advance = match text_system.em_advance(font_id, font_size) {
            Ok(advance) => f32::from(advance),
            Err(error) => {
                log_error("measuring the terminal font", &error);
                return None;
            }
        };
        let ascent = f32::from(text_system.ascent(font_id, font_size));
        let descent = f32::from(text_system.descent(font_id, font_size)).abs();
        let cell = CellMetrics::new(
            FaceMetrics {
                advance: advance * scale,
                ascent: ascent * scale,
                descent: descent * scale,
            },
            scale,
        );
        let insets = GridInsets {
            left: pane.settings.padding_x.start,
            right: pane.settings.padding_x.end,
            top: pane.settings.padding_y.start,
            bottom: pane.settings.padding_y.end,
        };
        let width = f32::from(bounds.size.width);
        let height = f32::from(bounds.size.height);
        let layout = PaneLayout {
            bounds,
            insets,
            cell,
            surface: surface_size(width, height, insets, cell),
        };
        pane.fit(layout, grid_size(width, height, insets, cell), cx);
        let is_focused = pane.is_focused(window);
        let is_lit = pane.blink.is_lit(Instant::now());
        let screen = pane.screen.as_mut()?;
        let highlights = screen.find_highlights();
        let mut frame = screen.frame().clone();
        show_highlights(&mut frame, &highlights, &pane.colors.search);
        let preedit = pane
            .keyboard
            .preedit
            .clone()
            .zip(frame.cursor)
            .map(|(text, cursor)| Preedit {
                text,
                column: cursor.column,
                row: cursor.row,
                foreground: pane.colors.foreground,
                background: pane.colors.background,
            });
        frame.cursor = frame
            .cursor
            .filter(|cursor| shows_cursor(is_focused, cursor.blinks, is_lit));
        Some(PaintState {
            frame,
            layout,
            font: pane.font.clone(),
            advance,
            faint_opacity: pane.settings.faint_opacity,
            is_focused,
            font_size,
            preedit,
        })
    })
}

fn paint(state: &PaintState, window: &mut Window, cx: &mut App) {
    let cell = state.layout.cell;
    let grid_origin = state.layout.bounds.origin
        + point(px(state.layout.insets.left), px(state.layout.insets.top));
    let cell_origin =
        |column: f32, row: f32| grid_origin + point(px(column * cell.width), px(row * cell.height));
    for (row_index, row) in state.frame.rows.iter().enumerate() {
        for span in background_spans(row) {
            let origin = cell_origin(f32::from(span.column), row_index as f32);
            let extent = size(px(f32::from(span.width) * cell.width), px(cell.height));
            window.paint_quad(fill(Bounds::new(origin, extent), hsla(span.color)));
        }
    }
    let cursor = state.frame.cursor.map(|cursor| {
        let rect = cursor_rect(
            &cursor,
            cell.width,
            cell.height,
            LINE_THICKNESS,
            state.is_focused,
        );
        (cursor, rect)
    });
    let is_lock = cursor.is_some_and(|(cursor, _)| cursor.shape == FrameCursorShape::Lock);
    let filled_block = cursor.filter(|(_, rect)| {
        !is_lock && !rect.is_hollow && rect.height == cell.height && rect.width >= cell.width
    });
    if let Some((cursor, rect)) = cursor
        && !rect.is_hollow
        && !is_lock
    {
        window.paint_quad(fill(cursor_bounds(grid_origin, rect), hsla(cursor.color)));
    }
    for (row_index, row) in state.frame.rows.iter().enumerate() {
        let cursor_column = cursor
            .filter(|(cursor, _)| usize::from(cursor.row) == row_index)
            .map(|(cursor, _)| cursor.column);
        for span in text_spans(row, cursor_column) {
            let look = &row.cells[span.cell];
            let is_under_block = filled_block.is_some_and(|(cursor, _)| {
                usize::from(cursor.row) == row_index && cursor.column == span.column
            });
            let color = match filled_block {
                Some((cursor, _)) if is_under_block => cursor.text_color,
                _ => look.foreground,
            };
            let row_origin = cell_origin(0.0, row_index as f32);
            paint_span(state, &span, look, color, row_origin, window);
        }
    }
    if let Some((cursor, rect)) = cursor
        && rect.is_hollow
    {
        window.paint_quad(outline(
            cursor_bounds(grid_origin, rect),
            hsla(cursor.color),
            BorderStyle::Solid,
        ));
    }
    if let Some((cursor, rect)) = cursor
        && is_lock
    {
        paint_lock(cursor_bounds(grid_origin, rect), cursor.color, window, cx);
    }
    if let Some(preedit) = &state.preedit {
        let origin = cell_origin(f32::from(preedit.column), f32::from(preedit.row));
        paint_preedit(state, preedit, origin, window, cx);
    }
}

/// Drawn as an icon, the glyph Ghostty uses being in no font this app ships.
fn paint_lock(cell: Bounds<Pixels>, color: Rgb, window: &mut Window, cx: &App) {
    let side = cell.size.width.min(cell.size.height);
    let bounds = Bounds::centered_at(cell.center(), size(side, side));
    let path = Icon::Lock.path().into();
    let unmoved = TransformationMatrix::unit();
    if let Err(error) = window.paint_svg(bounds, path, None, unmoved, hsla(color), cx) {
        log_error("painting the cursor of a password prompt", &error);
    }
}

/// Ghostty draws composing text over the grid in the default foreground,
/// underlined.
fn paint_preedit(
    state: &PaintState,
    preedit: &Preedit,
    origin: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let cell = state.layout.cell;
    let color = hsla(preedit.foreground);
    let run = TextRun {
        len: preedit.text.len(),
        font: state.font.clone(),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line =
        window
            .text_system()
            .shape_line(preedit.text.clone().into(), state.font_size, &[run], None);
    let width = f32::from(line.width);
    window.paint_quad(fill(
        Bounds::new(origin, size(px(width), px(cell.height))),
        hsla(preedit.background),
    ));
    let painted = line.paint(origin, px(cell.height), TextAlign::Left, None, window, cx);
    if let Err(error) = painted {
        log_error("painting composed text", &error);
    }
    let below_baseline = cell.height - cell.baseline;
    let y = cell.baseline + (below_baseline / 2.0).round();
    paint_line(origin, 0.0, y, width, color, window);
}

/// Each glyph goes to its character's cell, as in Ghostty; GPUI's line
/// painting spaces by the font's advance, drifting off whole-pixel cells.
fn paint_span(
    state: &PaintState,
    span: &TextSpan,
    look: &FrameCell,
    color: Rgb,
    row_origin: Point<Pixels>,
    window: &mut Window,
) {
    let cell = state.layout.cell;
    let mut color = hsla(color);
    if look.faint {
        color.a *= state.faint_opacity;
    }
    let run = TextRun {
        len: span.text.len(),
        font: styled_font(&state.font, look),
        color,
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
            let cells_in = f32::from(glyph_cell(span, glyph.index));
            let offset = f32::from(glyph.position.x) - cells_in * state.advance;
            let origin = row_origin
                + point(
                    px(span_x + cells_in * cell.width + offset),
                    px(baseline_y) + glyph.position.y,
                );
            let painted = if glyph.is_emoji {
                window.paint_emoji(origin, shaped_run.font_id, glyph.id, font_size)
            } else {
                window.paint_glyph(origin, shaped_run.font_id, glyph.id, font_size, color)
            };
            if let Err(error) = painted {
                log_error("painting terminal text", &error);
            }
        }
    }
    let span_width = f32::from(span.cell_count) * cell.width;
    let below_baseline = cell.height - cell.baseline;
    if look.underline != Underline::None {
        let line_color = look.underline_color.map_or(color, hsla);
        let y = baseline_y + (below_baseline / 2.0).round();
        paint_line(row_origin, span_x, y, span_width, line_color, window);
    }
    if look.strikethrough {
        let y = (baseline_y - cell.baseline * 0.3).round();
        paint_line(row_origin, span_x, y, span_width, color, window);
    }
}

fn paint_line(
    row_origin: Point<Pixels>,
    x: f32,
    y: f32,
    width: f32,
    color: Hsla,
    window: &mut Window,
) {
    window.paint_quad(fill(
        Bounds::new(
            row_origin + point(px(x), px(y)),
            size(px(width), px(LINE_THICKNESS)),
        ),
        color,
    ));
}

fn styled_font(font: &Font, look: &FrameCell) -> Font {
    Font {
        weight: if look.bold {
            FontWeight::BOLD
        } else {
            FontWeight::NORMAL
        },
        style: if look.italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        },
        ..font.clone()
    }
}

fn cursor_bounds(grid_origin: Point<Pixels>, rect: CursorRect) -> Bounds<Pixels> {
    Bounds::new(
        grid_origin + point(px(rect.x), px(rect.y)),
        size(px(rect.width), px(rect.height)),
    )
}
