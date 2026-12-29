//! A blinking cursor over an empty cell, shown and hidden by the system's compositor: a paint
//! of the pane presents the whole window. See docs/design/terminals/drawing.md.

use std::rc::Rc;

use gpui::{App, Context, Entity, Window};
use multishell_platform::{CompositedRectangle, PlacedRectangle, is_capturing_window};
use multishell_terminal::pane_painter::{PaintState, plain_cursor};
use multishell_ui::components::window_cover::is_a_cover_up;

use super::TerminalPane;
use crate::find::HasFindBar;

/// Kept by the pane's element, so a pane no longer drawn takes its cursor with it.
#[derive(Default)]
pub(super) struct HeldCursor(Option<Rc<CompositedRectangle>>);

impl HeldCursor {
    pub(super) fn let_go(&mut self) {
        self.0 = None;
    }
}

impl TerminalPane {
    /// Whether the compositor has the cursor, which the pane is then not to paint. It takes one
    /// over in the dark half of a blink, when neither shows.
    pub(super) fn composite_cursor(
        &mut self,
        held: &Entity<HeldCursor>,
        state: &PaintState,
        is_lit: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let place = self.compositor_place(state, window, cx);
        let cursor = held.update(cx, |held, cx| {
            let last = held.0.take().filter(|it| Some(it.place()) == place);
            held.0 = last.or_else(|| {
                let place = place.filter(|_| !is_lit)?;
                CompositedRectangle::hidden(place, window, cx).map(Rc::new)
            });
            held.0.clone()
        });
        self.composited_cursor = cursor.as_ref().map(Rc::downgrade).unwrap_or_default();
        if let Some(cursor) = &cursor {
            cursor.set_shown(is_lit);
        }
        cursor.is_some()
    }

    /// `None` where it does not blink or something is drawn over it or in its cell.
    fn compositor_place(
        &self,
        state: &PaintState,
        window: &Window,
        cx: &App,
    ) -> Option<PlacedRectangle> {
        let blinks = state.is_focused && state.frame.cursor.is_some_and(|it| it.blinks);
        let is_covered =
            self.open_find_field().is_some() || is_a_cover_up(cx) || cx.has_active_drag();
        if !blinks || is_covered || is_capturing_window(cx) {
            return None;
        }
        let (bounds, color) = plain_cursor(state, window)?;
        Some(PlacedRectangle::new(bounds, color, window))
    }
}
