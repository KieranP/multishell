//! A bubble under the control that shows it, pointing at it, as an AppKit popover: a press
//! on the control opens or closes it, a press anywhere else closes it.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, App, Bounds, Div, ElementId, Hsla, PathBuilder, Pixels, Point,
    SharedString, Stateful, Window, anchored, canvas, deferred, div, point, prelude::*, px,
};

use crate::components::keyboard_control::KeyboardControl;
use crate::components::screen_reader::read_text;
use crate::components::window_cover::WindowCover;
use crate::metrics::HAIRLINE_THICKNESS;

const TEXT_WIDTH: f32 = 320.0;
const PADDING: f32 = 16.0;
const POPOVER_CORNER_RADIUS: f32 = 18.0;
/// AppKit's line, where GPUI's default is taller.
const TEXT_LINE_SHARE: f32 = 1.25;
const ARROW_HEIGHT: f32 = 10.5;
const ARROW_HALF_WIDTH: f32 = 15.0;
/// Between the arrow's tip and the trigger.
const TIP_CLEARANCE: f32 = 2.0;
pub(super) const WINDOW_MARGIN: f32 = 8.0;
const BUBBLE_SELECTOR: &str = "popover-bubble";

#[derive(Clone, Copy, Debug)]
pub struct PopoverColors {
    pub background: Hsla,
    pub border: Hsla,
    pub text: Hsla,
}

/// `trigger` with its bubble; the open state lives as long as the trigger is
/// drawn, so a page that goes takes its bubble with it.
#[derive(IntoElement)]
pub struct Popover {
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
    pub fn new(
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
        let text = read_text("popover-text", text)
            .text_size(px(text_size))
            .line_height(px(text_size * TEXT_LINE_SHARE));
        Popover::new(id, trigger, text, colors)
    }

    pub fn sized(mut self, content_width: f32, padding: f32) -> Popover {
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
        let trigger = self.trigger.on_menu_press_or_key(move |_, _, cx| {
            toggled.update(cx, |is_open, cx| {
                *is_open = !*is_open;
                cx.notify();
            });
        });
        // Beside the trigger, not in it: a key pressed in the bubble is not its own.
        div()
            .flex_none()
            .flex()
            .relative()
            .child(trigger)
            .children(bubble)
    }
}

/// The face of what hangs under a trigger, in the colours its arrow takes.
pub(super) fn popover_card(colors: PopoverColors) -> Div {
    div()
        .rounded(px(POPOVER_CORNER_RADIUS))
        .border(px(HAIRLINE_THICKNESS))
        .border_color(colors.border)
        .bg(colors.background)
        .shadow_md()
        .text_color(colors.text)
}

/// The bubble alone, for a trigger whose view holds the open state. `dismiss`
/// runs after the outside press's own handlers, so one on the trigger closes it.
pub fn popover_bubble(
    content: AnyElement,
    content_width: f32,
    padding: f32,
    colors: PopoverColors,
    dismiss: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let dismiss = Rc::new(dismiss);
    let card = popover_card(colors)
        .id(BUBBLE_SELECTOR)
        .debug_selector(|| BUBBLE_SELECTOR.to_owned())
        .occlude()
        .w(px(content_width + 2.0 * padding))
        .p(px(padding))
        // The trigger may stand in a row that keeps to one line.
        .whitespace_normal()
        .child(content)
        .on_mouse_down_out(move |_, window, cx| {
            let dismiss = dismiss.clone();
            window.defer(cx, move |window, cx| dismiss(window, cx));
        });
    under_its_trigger(card, colors)
}

/// Below the middle of the trigger it is a child of, kept in the window, with an arrow in the
/// card's own colours.
pub(super) fn under_its_trigger(card: impl IntoElement, colors: PopoverColors) -> AnyElement {
    let trigger_end = Rc::new(Cell::new(Point::default()));
    let measured = trigger_end.clone();
    let measure = canvas(
        move |bounds, _, _| measured.set(bounds.origin),
        |_, _, _, _| {},
    );
    let arrow = canvas(
        |_, _, _| {},
        move |card, (), window, _| paint_arrow(card, trigger_end.get(), colors, window),
    );
    div()
        .absolute()
        .top_full()
        .left_1_2()
        .child(measure.absolute().size_0())
        .child(
            div().pt(px(ARROW_HEIGHT + TIP_CLEARANCE)).child(
                deferred(
                    anchored()
                        .anchor(Anchor::TopCenter)
                        .snap_to_window_with_margin(px(WINDOW_MARGIN))
                        .child(
                            div()
                                .id("popover-layer")
                                .relative()
                                .child(WindowCover)
                                .child(card)
                                .child(arrow.absolute().inset_0()),
                        ),
                )
                .with_priority(1),
            ),
        )
        .into_any_element()
}

/// Where the arrow's middle meets `card`, or `None` for a card the window's edge pushed over the
/// trigger, which then has nothing to point at.
fn arrow_middle(card: Bounds<Pixels>, trigger_end: Point<Pixels>) -> Option<Point<Pixels>> {
    let is_under_trigger = card.top() - trigger_end.y >= px(ARROW_HEIGHT);
    let from_corner = px(POPOVER_CORNER_RADIUS + ARROW_HALF_WIDTH);
    let nearest = card.left() + from_corner;
    let farthest = card.right() - from_corner;
    (is_under_trigger && nearest <= farthest)
        .then(|| point(trigger_end.x.clamp(nearest, farthest), card.top()))
}

fn paint_arrow(
    card: Bounds<Pixels>,
    trigger_end: Point<Pixels>,
    colors: PopoverColors,
    window: &mut Window,
) {
    let Some(middle) = arrow_middle(card, trigger_end) else {
        return;
    };
    let half = ARROW_HALF_WIDTH;
    let at = |x: f32, y: f32| middle + point(px(x), px(y));
    let outline = |mut path: PathBuilder, base: f32| {
        path.move_to(at(-half, base));
        path.cubic_bezier_to(
            at(0.0, -ARROW_HEIGHT),
            at(-half / 2.0, base),
            at(-half / 3.0, -ARROW_HEIGHT),
        );
        path.cubic_bezier_to(
            at(half, base),
            at(half / 3.0, -ARROW_HEIGHT),
            at(half / 2.0, base),
        );
        path.build()
    };
    // Its base goes over the card's own edge there.
    if let Ok(fill) = outline(PathBuilder::fill(), HAIRLINE_THICKNESS) {
        window.paint_path(fill, colors.background);
    }
    if let Ok(edge) = outline(
        PathBuilder::stroke(px(HAIRLINE_THICKNESS)),
        HAIRLINE_THICKNESS / 2.0,
    ) {
        window.paint_path(edge, colors.border);
    }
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
    fn help_too_long_for_one_line_wraps_in_a_trigger_that_keeps_to_one() {
        struct OneLineRow;
        impl Render for OneLineRow {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let colors = PopoverColors {
                    background: Hsla::default(),
                    border: Hsla::default(),
                    text: Hsla::default(),
                };
                let help = "How many ports each block holds. ".repeat(6);
                let trigger = div().id("trigger").size(px(20.0));
                let help = Popover::text("help", trigger, help.into(), 12.0, colors);
                div()
                    .size_full()
                    .child(div().whitespace_nowrap().child(help))
            }
        }
        let mut cx = TestAppContext::single();
        let (_, cx) = cx.add_window_view(|_, _| OneLineRow);
        press(cx, point(px(10.0), px(10.0)));
        let height = cx.debug_bounds(BUBBLE_SELECTOR).unwrap().size.height;
        assert!(height >= px(2.0 * 15.0 + 2.0 * PADDING), "{height}");
    }

    #[test]
    fn the_arrow_points_at_the_trigger_but_stays_off_the_cards_corners() {
        let card = Bounds::new(point(px(100.0), px(50.0)), gpui::size(px(200.0), px(80.0)));
        let middle = |x, y| arrow_middle(card, point(px(x), px(y))).map(|it| it.x);
        let above = 50.0 - ARROW_HEIGHT - TIP_CLEARANCE;
        assert_eq!(middle(180.0, above), Some(px(180.0)));
        assert_eq!(middle(101.0, above), Some(px(133.0)));
        assert_eq!(middle(299.0, above), Some(px(267.0)));
        assert_eq!(middle(180.0, 60.0), None);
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
