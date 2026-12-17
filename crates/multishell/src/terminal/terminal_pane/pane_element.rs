//! Lays the grid out, resizing the session to fit, and paints backgrounds,
//! text, then the cursor.

mod grid_painter;
mod image_painter;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    App, BorderStyle, Bounds, ContentMask, Corners, DispatchPhase, ElementInputHandler, Entity,
    Hitbox, HitboxBehavior, Hsla, MouseMoveEvent, MouseUpEvent, Pixels, Point, RenderImage, Rgba,
    TransformationMatrix, Window, canvas, fill, outline, point, prelude::*, px, size,
};
use libghostty_vt::color::Rgb;
use libghostty_vt::render::ImageLayer;
use multishell_daemon::TerminalSize;

use self::grid_painter::GridPainter;
use self::image_painter::paint_images;
use super::{PaneLayout, TerminalPane};
use crate::app::log_error;
use crate::icons::Icon;
use crate::terminal::background_image::{background_image_pixels, placed};
use crate::terminal::cell_sprites::CellSprites;
use crate::terminal::composed_text::show_composed;
use crate::terminal::config::PaddingColor;
use crate::terminal::cursor_blink::shows_cursor;
use crate::terminal::font_lines::font_lines;
use crate::terminal::frame::{Frame, FrameCursor, FrameCursorShape};
use crate::terminal::grid_geometry::{
    CellMetrics, FaceMetrics, GridInsets, balanced_insets, grid_size, surface_size,
};
use crate::terminal::line_metrics::LineMetrics;
use crate::terminal::links::underline;
use crate::terminal::pointer_style::link_look;
use crate::terminal::row_layout::{
    BackgroundSpan, CursorPlace, CursorRect, background_spans, cursor_rect, is_coloured_throughout,
};
use crate::terminal::screen::show_highlights;
use crate::terminal::terminal_font::TerminalFonts;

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
    fonts: Rc<TerminalFonts>,
    /// Whether a ligature comes apart under the cursor.
    breaks_at_cursor: bool,
    /// The font's own advance, which shaping spaces glyphs by.
    advance: f32,
    faint_opacity: f32,
    cursor_opacity: f32,
    cell_background_opacity: f32,
    padding_color: PaddingColor,
    background_image: Option<(Arc<RenderImage>, Vec<Bounds<Pixels>>)>,
    is_focused: bool,
    font_size: Pixels,
    lines: LineMetrics,
    sprites: Rc<RefCell<CellSprites>>,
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
    let (link, pointer, program_hears_click) = pane.update(cx, |pane, cx| {
        let link = pane.link_to_show(is_hovered, window, cx);
        (
            link,
            pane.pointer_to_show(held),
            pane.program_hears_click(held),
        )
    });
    let Some(link) = link else {
        window.set_cursor_style(pointer, hitbox);
        return;
    };
    let look = link_look(program_hears_click, pointer);
    window.set_cursor_style(look.pointer, hitbox);
    if look.is_underlined {
        underline(frame, &link.cells);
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
    let font_id = text_system.resolve_font(&pane.fonts.faces.regular);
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
    let cell = CellMetrics::new(face, &pane.settings.adjustments, scale);
    let insets = GridInsets {
        left: pane.settings.padding_x.start,
        right: pane.settings.padding_x.end,
        top: pane.settings.padding_y.start,
        bottom: pane.settings.padding_y.end,
    };
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    let size = grid_size(width, height, insets, cell);
    let balance = pane.settings.padding_balance;
    let insets = balanced_insets((width, height), insets, cell, size, balance);
    let layout = PaneLayout {
        bounds,
        insets,
        cell,
        surface: surface_size(width, height, insets, cell),
    };
    Some(LaidOutGrid {
        layout,
        size,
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
        let font_id = text_system.resolve_font(&pane.fonts.faces.regular);
        let x_height = f32::from(text_system.x_height(font_id, font_size));
        let lines = LineMetrics::new(
            font_lines(&pane.fonts.faces.regular, cx),
            f32::from(font_size) * scale,
            x_height * scale,
            cell,
            &pane.settings.adjustments,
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
        if let Some(composed) = &pane.keyboard.preedit {
            show_composed(&mut frame, composed, pane.colors.foreground);
        }
        frame.cursor = frame
            .cursor
            .filter(|cursor| shows_cursor(is_focused, cursor.blinks, is_lit));
        Some(PaintState {
            frame,
            layout,
            fonts: pane.fonts.clone(),
            breaks_at_cursor: pane.settings.font.breaks_at_cursor,
            advance,
            faint_opacity: pane.settings.faint_opacity,
            cursor_opacity: pane.settings.cursor_opacity,
            cell_background_opacity: match pane.settings.has_opacity_in_cells {
                true => pane.settings.background_opacity,
                false => 1.0,
            },
            padding_color: pane.settings.padding_color,
            background_image: background_image_pixels(cx).map(|pixels| {
                let unscaled = pixels
                    .size(0)
                    .map(|side| px(i32::from(side) as f32 / scale));
                let places = placed(bounds, unscaled, &pane.settings.background_image);
                (pixels, places)
            }),
            is_focused,
            font_size,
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
    paint_background_image(state, window);
    paint_images(state, ImageLayer::BelowBackground, grid_origin, window);
    window.paint_layer(|window| {
        for (row_index, row) in state.frame.rows.iter().enumerate() {
            for span in background_spans(row) {
                let origin = cell_origin(f32::from(span.column), row_index as f32);
                let extent = size(px(f32::from(span.width) * cell.width), px(cell.height));
                let cells = Bounds::new(origin, extent);
                let filled = over_padding(cells, &span, row_index, state);
                let color = hsla(span.color).opacity(state.cell_background_opacity);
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
    let cursor_color = |cursor: &FrameCursor| match state.is_focused {
        true => hsla(cursor.color).opacity(state.cursor_opacity),
        false => hsla(cursor.color),
    };
    let is_lock = cursor.is_some_and(|(cursor, _)| cursor.shape == FrameCursorShape::Lock);
    let filled_block =
        cursor.filter(|(cursor, rect)| cursor.shape == FrameCursorShape::Block && !rect.is_hollow);
    if let Some((cursor, rect)) = filled_block {
        window.paint_quad(fill(
            cursor_bounds(grid_origin, rect),
            cursor_color(&cursor),
        ));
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
        window.paint_quad(fill(
            cursor_bounds(grid_origin, rect),
            cursor_color(&cursor),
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
    if let Some((cursor, rect)) = cursor
        && is_lock
    {
        paint_lock(cursor_bounds(grid_origin, rect), cursor.color, window, cx);
    }
    paint_images(state, ImageLayer::AboveText, grid_origin, window);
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
        PaddingColor::Extend => is_coloured_throughout(row),
        PaddingColor::ExtendAlways => true,
    };
    let pane = state.layout.bounds;
    let (mut start, mut end) = (cells.origin, cells.bottom_right());
    if span.column == 0 {
        start.x = pane.left();
    }
    if usize::from(span.column + span.width) == row.cells.len() {
        end.x = pane.right();
    }
    if row_index == 0 && grows_past_row {
        start.y = pane.top();
    }
    if row_index + 1 == rows.len() && grows_past_row {
        end.y = pane.bottom();
    }
    Bounds::from_corners(start, end)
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

fn cursor_bounds(grid_origin: Point<Pixels>, rect: CursorRect) -> Bounds<Pixels> {
    Bounds::new(
        grid_origin + point(px(rect.x), px(rect.y)),
        size(px(rect.width), px(rect.height)),
    )
}
