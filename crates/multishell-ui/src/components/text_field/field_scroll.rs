//! How far a field is scrolled, by the wheel, by pages and by its scroll bar.

use std::ops::Range;

use gpui::{App, Context, Entity, Pixels, ScrollEvent, Window, px};

use super::{CARET_WIDTH, TextField};
use crate::components::scroll_bar::{ScrollExtent, Scrollable};
use crate::metrics::rows_per_page;

#[derive(Clone)]
pub(super) struct FieldLines(pub(super) Entity<TextField>);

impl Scrollable for FieldLines {
    fn extent(&self, cx: &App) -> ScrollExtent {
        let field = self.0.read(cx);
        let text = field.last_layout.as_ref().map(|it| it.height());
        let view = field.last_bounds.map(|it| it.size.height);
        let past = text.unwrap_or_default() - view.unwrap_or_default();
        ScrollExtent {
            offset: f32::from(field.scroll.y),
            furthest: f32::from(past).max(0.0),
        }
    }

    fn scroll_to(&self, offset: f32, cx: &mut App) {
        self.0.update(cx, |field, cx| {
            field.scroll.y = px(offset);
            cx.notify();
        });
    }
}

impl TextField {
    pub(super) fn lines_per_page(&self) -> isize {
        let (Some(bounds), Some(layout)) = (self.last_bounds, self.last_layout.as_ref()) else {
            return 1;
        };
        rows_per_page(bounds.size.height.into(), layout.line_height().into()) as isize
    }

    pub(super) fn scroll_by_pages(&mut self, pages: isize, cx: &mut Context<Self>) {
        if let Some(layout) = self.last_layout.clone() {
            let lines = pages * self.lines_per_page();
            self.scroll_down_by(layout.line_height() * lines as f32);
            cx.notify();
        }
    }

    pub(super) fn scroll_down_by(&mut self, distance: Pixels) {
        if let (Some(bounds), Some(layout)) = (self.last_bounds, self.last_layout.as_ref()) {
            let scrolled = f32::from(self.scroll.y + distance);
            let view = f32::from(bounds.size.height);
            self.scroll.y = px(scroll_within(scrolled, view, f32::from(layout.height())));
        }
    }

    pub(super) fn scroll_across_by(&mut self, distance: Pixels) {
        if let (Some(bounds), Some(layout)) = (self.last_bounds, self.last_layout.as_ref()) {
            let scrolled = f32::from(self.scroll.x + distance);
            let content = f32::from(layout.width()) + CARET_WIDTH;
            let view = f32::from(bounds.size.width);
            self.scroll.x = self.aligned(scroll_within(scrolled, view, content), view, content);
        }
    }

    /// The scroll across one line, before its start where shorter text is held
    /// at the right edge.
    pub(super) fn aligned(&self, scroll: f32, view: f32, content: f32) -> Pixels {
        match self.is_aligned_right {
            true => px(scroll.min(content - view)),
            false => px(scroll),
        }
    }

    /// Taken only when the text moves, so a field with nowhere to scroll
    /// leaves the wheel to what holds it.
    pub(super) fn wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(layout) = self.last_layout.as_ref() else {
            return;
        };
        let delta = event.delta.pixel_delta(layout.line_height());
        let before = self.scroll;
        if self.line_limits.is_some() {
            self.scroll_down_by(-delta.y);
        } else {
            self.scroll_across_by(-delta.x);
        }
        if self.scroll != before {
            cx.stop_propagation();
            cx.notify();
        }
    }
}

/// The scroll along one axis that keeps `shown` in a view `view` long over
/// content `content` long, moving no further than it must.
pub(super) fn scroll_revealing(scroll: f32, shown: Range<f32>, view: f32, content: f32) -> f32 {
    let mut scroll = scroll;
    if shown.end - scroll > view {
        scroll = shown.end - view;
    }
    if shown.start < scroll {
        scroll = shown.start;
    }
    scroll_within(scroll, view, content)
}

/// Held so the content never leaves a gap at the view's far end.
pub(super) fn scroll_within(scroll: f32, view: f32, content: f32) -> f32 {
    scroll.min(content - view).max(0.0)
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Focusable, TestAppContext, Window, div, hsla, prelude::*};

    use super::super::{TEXT_FIELD_SCROLL_BAR, TextFieldColors};
    use super::*;
    use crate::components::context_menu::ContextMenuColors;
    use crate::components::scroll_bar::{drag_thumb_for_test, is_thumb_drawn_for_test};

    const LINE_COUNT: usize = 30;

    struct Host(Entity<TextField>);

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(px(200.0)).child(self.0.clone())
        }
    }

    #[test]
    fn a_caret_past_the_view_scrolls_it_just_into_sight() {
        assert_eq!(scroll_revealing(0.0, 140.0..141.0, 100.0, 141.0), 41.0);
    }

    #[test]
    fn a_caret_before_the_view_scrolls_back_to_it() {
        assert_eq!(scroll_revealing(41.0, 10.0..11.0, 100.0, 141.0), 10.0);
    }

    #[test]
    fn a_caret_in_sight_leaves_the_scroll_alone() {
        assert_eq!(scroll_revealing(20.0, 50.0..51.0, 100.0, 141.0), 20.0);
    }

    #[test]
    fn content_shorter_than_the_view_never_scrolls() {
        assert_eq!(scroll_within(30.0, 100.0, 60.0), 0.0);
    }

    #[test]
    fn the_thumb_scrolls_the_lines_to_their_end_and_leaves_the_caret_and_the_keyboard() {
        let mut cx = TestAppContext::single();
        let (host, cx) = cx.add_window_view(|window, cx| {
            let color = hsla(0.0, 0.0, 0.0, 1.0);
            let colors = TextFieldColors {
                text: color,
                caret: color,
                placeholder: color,
                selection: color,
                menu: ContextMenuColors {
                    background: color,
                    border: color,
                    text: color,
                    highlight: color,
                },
            };
            Host(cx.new(|cx| {
                TextField::new(colors, window, cx)
                    .multi_line(4..=4)
                    .with_scroll_bar()
            }))
        });
        let field = host.read_with(cx, |host, _| host.0.clone());
        cx.update(|window, cx| window.focus(&field.focus_handle(cx), cx));
        cx.run_until_parked();
        assert!(!is_thumb_drawn_for_test(TEXT_FIELD_SCROLL_BAR, cx));
        field.update(cx, |field, cx| {
            field.set_text(&"line\n".repeat(LINE_COUNT), cx);
            field.edit(|edited| edited.move_to_start(), cx);
        });
        cx.run_until_parked();
        let offset =
            |cx: &gpui::VisualTestContext| cx.read(|cx| FieldLines(field.clone()).extent(cx));
        assert_eq!(offset(cx).offset, 0.0);

        drag_thumb_for_test(TEXT_FIELD_SCROLL_BAR, 500.0, cx);

        let scrolled = offset(cx);
        assert!(scrolled.furthest > 0.0);
        assert_eq!(scrolled.offset, scrolled.furthest);
        field.read_with(cx, |field, _| assert_eq!(field.edited.selection(), 0..0));
        assert!(cx.update(|window, cx| field.focus_handle(cx).is_focused(window)));
    }
}
