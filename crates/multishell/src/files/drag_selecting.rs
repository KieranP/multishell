//! A drag over a file's rows, in its tab and in All changes: it selects text, or
//! picks lines to comment on when it began in the gutter.

use gpui::{
    AnyElement, App, Context, DispatchPhase, Entity, Font, IntoElement, MouseButton,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, Styled, Task, Window, canvas,
};
use multishell_platform::selection_clipboard;
use multishell_ui::autoscroll::follow_autoscroll;
use multishell_ui::clipboard::copy_text;
use multishell_ui::components::context_menu::menu_at_click;
use multishell_ui::metrics::Metrics;
use multishell_ui::text_width::shaped_line;
use multishell_ui::theme::Theme;

use super::diff::text_selection::nearest_offset;
use super::review::{HostsReviewCards, LineSelection, comment_items};
use super::text_menu::{TextMenu, text_menu_items};

/// The pointer's part in a selection under way.
#[derive(Default)]
pub(super) struct SelectionPointer {
    pub(super) is_selecting: bool,
    /// Where it last was in the window, for the next autoscroll step.
    pub(super) position: Option<Point<Pixels>>,
    autoscroll: Option<Task<()>>,
}

/// A view whose gutter a drag picks lines in, to comment on.
pub(super) trait GutterDragging: HostsReviewCards {
    fn is_dragging_gutter(&self) -> bool;
    fn drag_gutter(&mut self, y: Pixels, cx: &mut Context<Self>);
    fn release_gutter(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn forget_gutter(&mut self);
    /// What Comment on Lines… writes on, and the file they are in.
    fn lines_to_comment_on(&self, cx: &App) -> Option<(LineSelection, String)>;
}

/// A view whose rows a drag selects in.
pub(super) trait DragSelecting: GutterDragging {
    fn pointer(&self) -> &SelectionPointer;
    fn pointer_mut(&mut self) -> &mut SelectionPointer;
    fn selected_text(&self, cx: &App) -> Option<String>;
    fn extend_to_pointer(&mut self, window: &Window, cx: &App);
    /// Which way the drag scrolls the text sideways, and which way its rows.
    fn autoscroll_directions(&self) -> (i32, i32);
    fn autoscroll_step(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn opened_text_menu(&self) -> Option<TextMenu>;
    fn text_menu_slot(&mut self) -> &mut Option<TextMenu>;

    /// Whether a press in the rows or the gutter is still held.
    fn is_dragging(&self) -> bool {
        self.pointer().is_selecting || self.is_dragging_gutter()
    }

    fn drag_rows(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        // A release the tab never heard, as when it was not drawn, ends the drag here.
        if event.pressed_button != Some(MouseButton::Left) {
            self.forget_gutter();
            self.end_selecting(cx);
            return;
        }
        if self.is_dragging_gutter() {
            return self.drag_gutter(event.position.y, cx);
        }
        self.pointer_mut().position = Some(event.position);
        self.extend_to_pointer(window, cx);
        let is_past_an_edge = self.autoscroll_directions() != (0, 0);
        let autoscroll = &mut self.pointer_mut().autoscroll;
        follow_autoscroll(
            autoscroll,
            is_past_an_edge,
            Self::autoscroll_step,
            window,
            cx,
        );
        cx.notify();
    }

    fn release_rows(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.button != MouseButton::Left {
            return;
        }
        if self.is_dragging_gutter() {
            self.release_gutter(window, cx);
        } else {
            self.end_selecting(cx);
        }
    }

    /// Linux's selection clipboard takes what a drag selected, as its text
    /// views do; a Mac has none.
    fn end_selecting(&mut self, cx: &mut Context<Self>) {
        *self.pointer_mut() = SelectionPointer::default();
        self.write_selection_clipboard(cx);
        cx.notify();
    }

    fn write_selection_clipboard(&self, cx: &mut Context<Self>) {
        if let Some(text) = self.selected_text(cx) {
            selection_clipboard::write(text, cx);
        }
    }

    fn copy_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.selected_text(cx) {
            copy_text(text, cx);
        }
    }

    fn open_text_menu(
        &self,
        theme: &Theme,
        metrics: Metrics,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let menu_of: fn(&mut Self) -> &mut Option<TextMenu> = Self::text_menu_slot;
        let opened_at = self.opened_text_menu()?;
        let can_copy = self.selected_text(cx).is_some();
        let mut items = comment_items(self.lines_to_comment_on(cx), menu_of, cx);
        items.extend(text_menu_items(can_copy, Self::copy_selection, menu_of, cx));
        Some(menu_at_click(
            opened_at, items, opened_at, menu_of, theme, metrics, cx,
        ))
    }
}

/// Over the rows, to hear a drag and release anywhere in the window, so a drag
/// begun in the rows goes on past their edges.
pub(super) fn drag_follower<V: DragSelecting>(view: Entity<V>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, _, window, _| follow_drags(&view, window),
    )
    .absolute()
    .size_full()
}

fn follow_drags<V: DragSelecting>(view: &Entity<V>, window: &mut Window) {
    let dragged = view.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble && dragged.read(cx).is_dragging() {
            dragged.update(cx, |view, cx| view.drag_rows(event, window, cx));
        }
    });
    let released = view.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble && released.read(cx).is_dragging() {
            released.update(cx, |view, cx| view.release_rows(event, window, cx));
        }
    });
}

/// The place between glyphs of `text`, drawn in the file font, nearest `x`.
pub(super) fn offset_at_x(window: &Window, font: &Font, size: f32, text: &str, x: f32) -> usize {
    let line = shaped_line(window.text_system(), font.clone(), size, text);
    let glyph_starts: Vec<(usize, f32)> = line
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .map(|glyph| (glyph.index, f32::from(glyph.position.x)))
        .collect();
    nearest_offset(&glyph_starts, (text.len(), f32::from(line.width)), x)
}
