//! A field of several lines as its scroll bar reads and moves it.

use gpui::{App, Entity, px};

use super::TextField;
use crate::components::scroll_bar::{ScrollExtent, Scrollable};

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

#[cfg(test)]
mod tests {
    use gpui::{Context, Focusable, TestAppContext, Window, div, hsla, prelude::*};

    use super::super::TextFieldColors;
    use super::*;
    use crate::components::context_menu::ContextMenuColors;
    use crate::components::scroll_bar::{drag_thumb_for_test, is_thumb_drawn_for_test};

    const BAR: &str = "text-field-scroll-bar";
    const LINE_COUNT: usize = 30;

    struct Host(Entity<TextField>);

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(px(200.0)).child(self.0.clone())
        }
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
        assert!(!is_thumb_drawn_for_test(BAR, cx));
        field.update(cx, |field, cx| {
            field.set_text(&"line\n".repeat(LINE_COUNT), cx);
            field.edit(|edited| edited.move_to_start(), cx);
        });
        cx.run_until_parked();
        let offset =
            |cx: &gpui::VisualTestContext| cx.read(|cx| FieldLines(field.clone()).extent(cx));
        assert_eq!(offset(cx).offset, 0.0);

        drag_thumb_for_test(BAR, 500.0, cx);

        let scrolled = offset(cx);
        assert!(scrolled.furthest > 0.0);
        assert_eq!(scrolled.offset, scrolled.furthest);
        field.read_with(cx, |field, _| assert_eq!(field.edited.selection(), 0..0));
        assert!(cx.update(|window, cx| field.focus_handle(cx).is_focused(window)));
    }
}
