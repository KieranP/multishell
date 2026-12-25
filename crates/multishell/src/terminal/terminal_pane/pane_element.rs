//! Lays a pane's grid out, resizing the session to fit, and gives the painter
//! what it paints.

use gpui::{
    App, Bounds, ContentMask, DispatchPhase, ElementInputHandler, Entity, Hitbox, HitboxBehavior,
    MouseMoveEvent, MouseUpEvent, Pixels, Window, canvas, prelude::*, px,
};
use multishell_terminal::background_image::image_behind;
use multishell_terminal::composed_text::show_composed;
use multishell_terminal::frame::{Frame, shows_cursor};
use multishell_terminal::links::underline;
use multishell_terminal::pane_layout::{self, LaidOutGrid, text_metrics};
use multishell_terminal::pane_painter::{PaintState, paint};
use multishell_terminal::pointer_style::link_look;
use multishell_terminal::screen::show_highlights;

use super::TerminalPane;
use super::composited_cursor::HeldCursor;

pub(super) fn grid(pane: Entity<TerminalPane>) -> impl IntoElement {
    let painted = pane.clone();
    canvas(
        move |bounds, window, cx| {
            let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
            (hitbox, prepaint(&pane, bounds, window, cx))
        },
        move |bounds, (hitbox, state), window, cx| {
            listen(&painted, bounds, window, cx);
            painted.update(cx, |pane, _| pane.pointer.hitbox = Some(hitbox.clone()));
            if let Some(mut state) = state {
                show_link(&painted, &hitbox, &mut state.frame, window, cx);
                // A frame held through a resize may be larger than the pane.
                let pane = Some(ContentMask { bounds });
                window.with_content_mask(pane, |window| paint(&state, window, cx));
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
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble {
            dragged.update(cx, |pane, cx| {
                pane.drag(event, window, cx);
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

pub(super) fn laid_out(
    pane: &mut TerminalPane,
    bounds: Bounds<Pixels>,
    window: &Window,
) -> Option<LaidOutGrid> {
    let font = pane.measured_font(window)?;
    let scale = window.scale_factor();
    Some(pane_layout::laid_out(&font, &pane.settings, bounds, scale))
}

fn prepaint(
    pane: &Entity<TerminalPane>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> Option<PaintState> {
    let held_cursor = window.use_keyed_state("composited-cursor", cx, |_, _| HeldCursor::default());
    let state = pane.update(cx, |pane, cx| {
        let LaidOutGrid { layout, size } = laid_out(pane, bounds, window)?;
        let font = pane.measured_font(window)?;
        let scale = window.scale_factor();
        let metrics = text_metrics(layout.cell, &font, &pane.settings, scale, cx);
        pane.fit(layout, size, cx);
        let sprites = pane.sprites_at(metrics.lines.sprites(layout.cell));
        let symbols = pane.symbols_at(metrics.symbols);
        let is_focused = pane.is_focused(window);
        let is_lit = pane.blink.is_lit(cx.background_executor().now());
        pane.play_images(cx);
        let screen = pane.screen.as_mut()?;
        let highlights = screen.find_highlights();
        let foreground = screen
            .default_foreground()
            .unwrap_or(pane.colors.foreground);
        let mut frame = screen.frame();
        let is_blinking = is_focused && frame.cursor.as_ref().is_some_and(|it| it.blinks);
        pane.follow_blink(is_blinking, is_lit, cx);
        show_highlights(&mut frame, &highlights, &pane.colors.search);
        if let Some(composed) = &pane.keyboard.preedit {
            show_composed(&mut frame, composed, foreground);
        }
        let mut state = PaintState {
            frame,
            layout,
            fonts: pane.fonts.clone(),
            breaks_at_cursor: pane.settings.font.breaks_at_cursor,
            advance: font.advance,
            faint_opacity: pane.settings.faint_opacity,
            cursor_opacity: pane.settings.cursor_opacity,
            cell_background_opacity: match pane.settings.has_opacity_in_cells {
                true => pane.settings.background_opacity,
                false => 1.0,
            },
            padding_color: pane.settings.padding_color,
            background_image: image_behind(
                bounds,
                window.scale_factor(),
                &pane.settings.background_image,
                cx,
            ),
            is_focused,
            font_size: px(pane.font_size()),
            lines: metrics.lines,
            sprites,
            symbols,
            characters: pane.characters.clone(),
        };
        let is_composited = pane.composite_cursor(&held_cursor, &state, is_lit, window, cx);
        state.frame.cursor = state
            .frame
            .cursor
            .filter(|it| !is_composited && shows_cursor(is_focused, it.blinks, is_lit));
        Some(state)
    });
    if state.is_none() {
        held_cursor.update(cx, |held, _| held.let_go());
    }
    state
}
