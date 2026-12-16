//! A bubble under the control that shows it, as an AppKit popover: a press on
//! the control opens or closes it, a press anywhere else closes it.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, ElementId, Hsla, SharedString, Stateful, Window, anchored, deferred, div,
    prelude::*, px,
};

use crate::components::context_menu::MenuButton;
use crate::components::screen_reader::read_text;
use crate::metrics::HAIRLINE_THICKNESS;

/// SwiftUI's InfoButton set its popover's text to this width, and the
/// popover's default padding around it.
const TEXT_WIDTH: f32 = 320.0;
const PADDING: f32 = 16.0;
const CORNER_RADIUS: f32 = 10.0;
const CLEARANCE: f32 = 4.0;
const WINDOW_MARGIN: f32 = 8.0;
const BUBBLE_SELECTOR: &str = "popover-bubble";

#[derive(Clone, Copy)]
pub(crate) struct PopoverColors {
    pub(crate) background: Hsla,
    pub(crate) border: Hsla,
    pub(crate) text: Hsla,
}

/// `trigger` with its bubble; the open state lives as long as the trigger is
/// drawn, so a page that goes takes its bubble with it.
#[derive(IntoElement)]
pub(crate) struct Popover {
    id: SharedString,
    trigger: Stateful<Div>,
    content: AnyElement,
    content_width: f32,
    padding: f32,
    colors: PopoverColors,
}

impl Popover {
    /// `id` keys the open state, unique among the trigger's siblings.
    /// `content` is laid out at the help text's width until `sized` says.
    pub(crate) fn new(
        id: impl Into<SharedString>,
        trigger: Stateful<Div>,
        content: impl IntoElement,
        colors: PopoverColors,
    ) -> Popover {
        Popover {
            id: id.into(),
            trigger,
            content: content.into_any_element(),
            content_width: TEXT_WIDTH,
            padding: PADDING,
            colors,
        }
    }

    pub(crate) fn text(
        id: impl Into<SharedString>,
        trigger: Stateful<Div>,
        text: SharedString,
        text_size: f32,
        colors: PopoverColors,
    ) -> Popover {
        let text = read_text("popover-text", text).text_size(px(text_size));
        Popover::new(id, trigger, text, colors)
    }

    pub(crate) fn sized(mut self, content_width: f32, padding: f32) -> Popover {
        self.content_width = content_width;
        self.padding = padding;
        self
    }
}

impl RenderOnce for Popover {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let is_open = window.use_keyed_state(ElementId::Name(self.id), cx, |_, _| false);
        let shown = *is_open.read(cx);
        let toggled = is_open.clone();
        let (content_width, padding, colors) = (self.content_width, self.padding, self.colors);
        let bubble = shown.then(|| {
            popover_bubble(
                self.content,
                content_width,
                padding,
                colors,
                move |_, cx| {
                    is_open.update(cx, |is_open, cx| {
                        *is_open = false;
                        cx.notify();
                    });
                },
            )
        });
        self.trigger
            .relative()
            .on_menu_press(move |_, _, cx| {
                toggled.update(cx, |is_open, cx| {
                    *is_open = !*is_open;
                    cx.notify();
                });
            })
            .children(bubble)
    }
}

/// The bubble alone, for a trigger whose view holds the open state. `dismiss`
/// runs after the outside press's own handlers, so one on the trigger closes it.
pub(crate) fn popover_bubble(
    content: AnyElement,
    content_width: f32,
    padding: f32,
    colors: PopoverColors,
    dismiss: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let dismiss = Rc::new(dismiss);
    let card = div()
        .id(BUBBLE_SELECTOR)
        .debug_selector(|| BUBBLE_SELECTOR.to_owned())
        .occlude()
        .w(px(content_width + 2.0 * padding))
        .p(px(padding))
        .rounded(px(CORNER_RADIUS))
        .border(px(HAIRLINE_THICKNESS))
        .border_color(colors.border)
        .bg(colors.background)
        .shadow_md()
        .text_color(colors.text)
        .child(content)
        .on_mouse_down_out(move |_, window, cx| {
            let dismiss = dismiss.clone();
            window.defer(cx, move |window, cx| dismiss(window, cx));
        });
    under_its_trigger(card)
}

/// Below the left edge of the trigger it is a child of, kept in the window.
pub(super) fn under_its_trigger(card: impl IntoElement) -> AnyElement {
    div()
        .absolute()
        .top_full()
        .left_0()
        .pt(px(CLEARANCE))
        .child(
            deferred(
                anchored()
                    .snap_to_window_with_margin(px(WINDOW_MARGIN))
                    .child(card),
            )
            .with_priority(1),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use gpui::{
        Context, Modifiers, MouseButton, Point, TestAppContext, VisualTestContext, hsla, point,
    };

    use super::*;

    struct OneTrigger;

    impl Render for OneTrigger {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let colors = PopoverColors {
                background: hsla(0., 0., 1., 1.),
                border: hsla(0., 0., 0.5, 1.),
                text: hsla(0., 0., 0., 1.),
            };
            let trigger = div().id("trigger").size(px(20.0));
            div()
                .size_full()
                .child(Popover::text("help", trigger, "Help".into(), 12.0, colors))
        }
    }

    fn press(cx: &mut VisualTestContext, at: Point<gpui::Pixels>) {
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
    }

    fn is_shown(cx: &mut VisualTestContext) -> bool {
        cx.debug_bounds(BUBBLE_SELECTOR).is_some()
    }

    #[test]
    fn a_press_on_the_trigger_opens_the_bubble_and_a_second_closes_it() {
        let mut cx = TestAppContext::single();
        let (_, cx) = cx.add_window_view(|_, _| OneTrigger);
        assert!(!is_shown(cx));
        press(cx, point(px(10.0), px(10.0)));
        assert!(is_shown(cx));
        press(cx, point(px(10.0), px(10.0)));
        assert!(!is_shown(cx));
    }

    #[test]
    fn a_press_outside_the_bubble_closes_it_and_one_inside_keeps_it() {
        let mut cx = TestAppContext::single();
        let (_, cx) = cx.add_window_view(|_, _| OneTrigger);
        press(cx, point(px(10.0), px(10.0)));
        let Some(bubble) = cx.debug_bounds(BUBBLE_SELECTOR) else {
            panic!("the bubble did not open");
        };
        press(cx, bubble.center());
        assert!(is_shown(cx));
        press(cx, point(px(300.0), px(500.0)));
        assert!(!is_shown(cx));
    }
}
