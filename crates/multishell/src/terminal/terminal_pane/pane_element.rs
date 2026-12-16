//! Lays the grid out, resizing the session to fit, and paints backgrounds,
//! text, the cursor, then what an input method is composing.

mod grid_painter;
mod image_painter;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    App, BorderStyle, Bounds, CursorStyle, DispatchPhase, ElementInputHandler, Entity, Font,
    Hitbox, HitboxBehavior, Hsla, MouseMoveEvent, MouseUpEvent, Pixels, Point, Rgba, TextAlign,
    TextRun, TransformationMatrix, Window, canvas, fill, outline, point, prelude::*, px, size,
};
use libghostty_vt::color::Rgb;
use libghostty_vt::render::ImageLayer;
use libghostty_vt::style::Underline;
use multishell_daemon::TerminalSize;

use self::grid_painter::GridPainter;
use self::image_painter::paint_images;
use super::{PaneLayout, TerminalPane};
use crate::app::log_error;
use crate::icons::Icon;
use crate::terminal::cell_sprites::CellSprites;
use crate::terminal::cursor_blink::shows_cursor;
use crate::terminal::font_lines::font_lines;
use crate::terminal::frame::{Frame, FrameCursorShape};
use crate::terminal::grid_geometry::{
    CellMetrics, FaceMetrics, GridInsets, grid_size, surface_size,
};
use crate::terminal::line_metrics::LineMetrics;
use crate::terminal::links::underline;
use crate::terminal::row_layout::{CursorLines, CursorRect, background_spans, cursor_rect};
use crate::terminal::row_lines::{LineKind, LineSpan, single_underline_top};
use crate::terminal::screen::show_highlights;

/// Ghostty's bar, underline and hollow cursors are one device pixel thick.
const CURSOR_THICKNESS: i32 = 1;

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
    lines: LineMetrics,
    sprites: Rc<RefCell<CellSprites>>,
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

pub(super) struct LaidOutGrid {
    layout: PaneLayout,
    pub(super) size: TerminalSize,
    /// The font's own advance, in points.
    advance: f32,
}

pub(super) fn laid_out(
    pane: &TerminalPane,
    bounds: Bounds<Pixels>,
    window: &Window,
) -> Option<LaidOutGrid> {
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
    let face = FaceMetrics {
        advance: advance * scale,
        ascent: ascent * scale,
        descent: descent * scale,
    };
    let cell = CellMetrics::new(face, scale);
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
    Some(LaidOutGrid {
        layout,
        size: grid_size(width, height, insets, cell),
        advance,
    })
}

fn prepaint(
    pane: &Entity<TerminalPane>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> Option<PaintState> {
    pane.update(cx, |pane, cx| {
        let LaidOutGrid {
            layout,
            size,
            advance,
        } = laid_out(pane, bounds, window)?;
        let cell = layout.cell;
        let font_size = px(pane.font_size());
        let scale = window.scale_factor();
        let text_system = window.text_system();
        let font_id = text_system.resolve_font(&pane.font);
        let x_height = f32::from(text_system.x_height(font_id, font_size));
        let lines = LineMetrics::new(
            font_lines(&pane.font.family, cx),
            f32::from(font_size) * scale,
            x_height * scale,
            cell,
        );
        pane.fit(layout, size, cx);
        let sprites = pane.sprites_at(lines.sprites(cell));
        let is_focused = pane.is_focused(window);
        let is_lit = pane.blink.is_lit(Instant::now());
        pane.play_images(cx);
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
            lines,
            sprites,
        })
    })
}

fn paint(state: &PaintState, window: &mut Window, cx: &mut App) {
    let cell = state.layout.cell;
    // On a whole pixel, as a fractional one would round two joined cells apart.
    let grid_origin = window.pixel_snap_point(
        state.layout.bounds.origin
            + point(px(state.layout.insets.left), px(state.layout.insets.top)),
    );
    let cell_origin =
        |column: f32, row: f32| grid_origin + point(px(column * cell.width), px(row * cell.height));
    paint_images(state, ImageLayer::BelowBackground, grid_origin, window);
    window.paint_layer(|window| {
        for (row_index, row) in state.frame.rows.iter().enumerate() {
            for span in background_spans(row) {
                let origin = cell_origin(f32::from(span.column), row_index as f32);
                let extent = size(px(f32::from(span.width) * cell.width), px(cell.height));
                window.paint_quad(fill(Bounds::new(origin, extent), hsla(span.color)));
            }
        }
    });
    paint_images(state, ImageLayer::BelowText, grid_origin, window);
    let cursor_lines = CursorLines {
        thickness: cell.points(CURSOR_THICKNESS),
        underline_top: cell.points(single_underline_top(
            state.lines,
            cell.height_pixels() as i32,
        )),
    };
    let cursor = state.frame.cursor.map(|cursor| {
        let rect = cursor_rect(
            &cursor,
            cell.width,
            cell.height,
            cursor_lines,
            state.is_focused,
        );
        (cursor, rect)
    });
    let is_lock = cursor.is_some_and(|(cursor, _)| cursor.shape == FrameCursorShape::Lock);
    let filled_block = cursor.filter(|(_, rect)| {
        !is_lock && !rect.is_hollow && rect.height == cell.height && rect.width >= cell.width
    });
    if let Some((cursor, rect)) = filled_block {
        window.paint_quad(fill(cursor_bounds(grid_origin, rect), hsla(cursor.color)));
    }
    let mut sprites = state.sprites.borrow_mut();
    let mut painter = GridPainter {
        state,
        grid_origin,
        cursor_cell: cursor.map(|(cursor, _)| (cursor.row, cursor.column)),
        block: filled_block.map(|(cursor, _)| cursor),
        sprites: &mut sprites,
    };
    painter.paint_rows(window, cx);
    if let Some((cursor, rect)) = cursor
        && !rect.is_hollow
        && !is_lock
        && filled_block.is_none()
    {
        window.paint_quad(fill(cursor_bounds(grid_origin, rect), hsla(cursor.color)));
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
            .border_widths(px(cursor_lines.thickness)),
        );
    }
    if let Some((cursor, rect)) = cursor
        && is_lock
    {
        paint_lock(cursor_bounds(grid_origin, rect), cursor.color, window, cx);
    }
    paint_images(state, ImageLayer::AboveText, grid_origin, window);
    if let Some(preedit) = &state.preedit {
        let origin = cell_origin(f32::from(preedit.column), f32::from(preedit.row));
        paint_preedit(&mut painter, preedit, origin, window, cx);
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
    painter: &mut GridPainter,
    preedit: &Preedit,
    origin: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let state = painter.state;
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
    let underline = LineSpan {
        column: preedit.column,
        cells: (width / cell.width).round().max(1.0) as u16,
        kind: LineKind::Underline(Underline::Single),
        color: preedit.foreground,
        is_faint: false,
    };
    painter.paint_line(preedit.row, &underline, color, window, cx);
}

fn cursor_bounds(grid_origin: Point<Pixels>, rect: CursorRect) -> Bounds<Pixels> {
    Bounds::new(
        grid_origin + point(px(rect.x), px(rect.y)),
        size(px(rect.width), px(rect.height)),
    )
}
