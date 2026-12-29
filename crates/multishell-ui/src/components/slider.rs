//! A knob dragged along a track through whole steps, a dot under each, as
//! AppKit's slider with tick marks draws; GPUI has none.

use std::ops::RangeInclusive;
use std::rc::Rc;

use gpui::accesskit::ActionData;
use gpui::{
    AccessibleAction, App, Canvas, DispatchPhase, Div, ElementId, Entity, Hitbox, HitboxBehavior,
    Hsla, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    Role, SharedString, Stateful, Window, canvas, div, prelude::*, px, relative,
};

use crate::components::keyboard_control::KeyboardControl;

const HEIGHT: f32 = 20.0;
const TRACK_HEIGHT: f32 = 6.0;
const KNOB_WIDTH: f32 = 20.0;
const KNOB_HEIGHT: f32 = 16.0;
const DOT_SIDE: f32 = 2.0;
/// From the middle of the track to a dot's top.
const DOT_DROP: f32 = 6.0;

#[derive(Clone, Copy, Debug)]
pub struct SliderColors {
    pub(super) track: Hsla,
    pub(super) filled: Hsla,
    pub(super) knob: Hsla,
    pub(super) tick: Hsla,
}

/// What the slider sets a value to, `range` stepping by one.
type SliderChange = Rc<dyn Fn(f64, &mut Window, &mut App)>;

/// The whole step nearest `x` along a track starting at `left`, `width` wide.
fn value_at(x: f32, left: f32, width: f32, range: &RangeInclusive<f64>) -> f64 {
    let travel = (width - KNOB_WIDTH).max(1.0);
    let share = f64::from(((x - left - KNOB_WIDTH / 2.0) / travel).clamp(0.0, 1.0));
    (range.start() + share * (range.end() - range.start())).round()
}

/// `value` a step up or down, kept in `range`.
fn stepped(value: f64, step: f64, range: &RangeInclusive<f64>) -> f64 {
    (value + step).clamp(*range.start(), *range.end())
}

/// How far along the knob's centre sits, 0 to 1.
fn share_of(value: f64, range: &RangeInclusive<f64>) -> f32 {
    let span = range.end() - range.start();
    if span <= 0.0 {
        return 0.0;
    }
    ((value - range.start()) / span).clamp(0.0, 1.0) as f32
}

pub fn slider(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: f64,
    range: RangeInclusive<f64>,
    colors: SliderColors,
    on_change: SliderChange,
) -> Stateful<Div> {
    let share = share_of(value, &range);
    let steps = (range.end() - range.start()).round().max(0.0) as usize;
    let ticks = (0..=steps).map(move |index| {
        let at = if steps == 0 {
            0.0
        } else {
            index as f32 / steps as f32
        };
        div()
            .absolute()
            .top_0()
            .left(relative(at))
            .ml(px(-DOT_SIDE / 2.0))
            .size(px(DOT_SIDE))
            .rounded_full()
            .bg(colors.tick)
    });
    let spoken_range = range.clone();
    let step_to = |step: f64| {
        let (value, change) = (stepped(value, step, &range), on_change.clone());
        move |_: Option<&ActionData>, window: &mut Window, cx: &mut App| change(value, window, cx)
    };
    let (step_up, step_down) = (step_to(1.0), step_to(-1.0));
    let (key_up, key_down) = (step_to(1.0), step_to(-1.0));
    let step_by_key = move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
        if event.keystroke.modifiers.modified() {
            return;
        }
        match &*event.keystroke.key {
            "right" | "up" => key_up(None, window, cx),
            "left" | "down" => key_down(None, window, cx),
            _ => return,
        }
        cx.stop_propagation();
    };
    div()
        .id(id)
        .role(Role::Slider)
        .aria_label(label.into())
        .aria_numeric_value(value)
        .aria_min_numeric_value(*spoken_range.start())
        .aria_max_numeric_value(*spoken_range.end())
        .aria_numeric_value_step(1.0)
        .on_a11y_action(AccessibleAction::Increment, step_up)
        .on_a11y_action(AccessibleAction::Decrement, step_down)
        .on_key_down(step_by_key)
        .reached_by_tab(KNOB_HEIGHT / 2.0)
        .relative()
        .w_full()
        .h(px(HEIGHT))
        .child(pointer_track(range, on_change).absolute().size_full())
        .child(
            div()
                .absolute()
                .top(px((HEIGHT - TRACK_HEIGHT) / 2.0))
                .left_0()
                .right_0()
                .h(px(TRACK_HEIGHT))
                .rounded_full()
                .bg(colors.track),
        )
        .child(
            div()
                .absolute()
                .top(px(HEIGHT / 2.0 + DOT_DROP))
                .left(px(KNOB_WIDTH / 2.0))
                .right(px(KNOB_WIDTH / 2.0))
                .children(ticks),
        )
        .child(
            div()
                .absolute()
                .top(px((HEIGHT - TRACK_HEIGHT) / 2.0))
                .left_0()
                .right(px(KNOB_WIDTH))
                .child(
                    div()
                        .h(px(TRACK_HEIGHT))
                        .w(relative(share))
                        .min_w(px(KNOB_WIDTH / 2.0))
                        .rounded_l_full()
                        .bg(colors.filled),
                )
                .child(
                    div()
                        .absolute()
                        .top(px((TRACK_HEIGHT - KNOB_HEIGHT) / 2.0))
                        .left(relative(share))
                        .w(px(KNOB_WIDTH))
                        .h(px(KNOB_HEIGHT))
                        .rounded_full()
                        .bg(colors.knob)
                        .shadow_sm(),
                ),
        )
}

/// Takes the pointer from a press on it until the release, heard for the whole
/// window, as a drag goes on outside.
fn pointer_track(range: RangeInclusive<f64>, on_change: SliderChange) -> Canvas<TrackHold> {
    canvas(
        |bounds, window, cx| TrackHold {
            hitbox: window.insert_hitbox(bounds, HitboxBehavior::Normal),
            is_held: window.use_keyed_state("is-held", cx, |_, _| false),
        },
        move |bounds, TrackHold { hitbox, is_held }, window, _| {
            let set = move |position: Point<Pixels>, window: &mut Window, cx: &mut App| {
                let (left, width) = (bounds.origin.x, bounds.size.width);
                let value = value_at(position.x.into(), left.into(), width.into(), &range);
                on_change(value, window, cx);
            };
            let set = Rc::new(set);
            let (pressed, set_pressed) = (is_held.clone(), set.clone());
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble
                    && event.button == MouseButton::Left
                    && hitbox.is_hovered(window)
                {
                    pressed.write(cx, true);
                    set_pressed(event.position, window, cx);
                }
            });
            let moved = is_held.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble || !*moved.read(cx) {
                    return;
                }
                if event.pressed_button == Some(MouseButton::Left) {
                    set(event.position, window, cx);
                } else {
                    moved.write(cx, false);
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                let is_release =
                    phase == DispatchPhase::Capture && event.button == MouseButton::Left;
                if is_release && *is_held.read(cx) {
                    is_held.write(cx, false);
                }
            });
        },
    )
}

struct TrackHold {
    hitbox: Hitbox,
    is_held: Entity<bool>,
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Modifiers, TestAppContext, VisualTestContext, point};

    use super::*;

    const WIDTH: f32 = 100.0 + KNOB_WIDTH;
    const LEFT: f32 = 200.0;
    const TOP: f32 = 100.0;

    struct Host {
        value: f64,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let colors = SliderColors {
                track: gpui::black(),
                filled: gpui::black(),
                knob: gpui::white(),
                tick: gpui::white(),
            };
            let host = cx.entity();
            let change: SliderChange = Rc::new(move |value, _, cx| {
                host.update(cx, |host, cx| {
                    host.value = value;
                    cx.notify();
                });
            });
            let drawn = slider("size", "Size", self.value, 0.0..=10.0, colors, change);
            div().size_full().child(
                div()
                    .absolute()
                    .left(px(LEFT))
                    .top(px(TOP))
                    .w(px(WIDTH))
                    .child(drawn),
            )
        }
    }

    /// Where the knob's centre is for `value`, `below` the slider's middle.
    fn place_of(value: f32, below: f32) -> Point<Pixels> {
        let x = LEFT + KNOB_WIDTH / 2.0 + value * 10.0;
        point(px(x), px(TOP + HEIGHT / 2.0 + below))
    }

    fn drag_to(place: Point<Pixels>, cx: &mut VisualTestContext) {
        cx.simulate_mouse_move(place, MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
    }

    #[test]
    fn a_held_slider_follows_the_pointer_anywhere_until_it_is_let_go() {
        let mut cx = TestAppContext::single();
        let (host, cx) = cx.add_window_view(|_, _| Host { value: 0.0 });
        let value = |cx: &VisualTestContext| host.read_with(cx, |host, _| host.value);

        cx.simulate_mouse_down(place_of(2.0, 0.0), MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(value(cx), 2.0);
        drag_to(place_of(6.0, 300.0), cx);
        assert_eq!(value(cx), 6.0);
        drag_to(place_of(40.0, -90.0), cx);
        assert_eq!(value(cx), 10.0);

        cx.simulate_mouse_up(place_of(7.0, 300.0), MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(place_of(3.0, 0.0), None, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(value(cx), 10.0);
    }

    #[test]
    fn a_drag_begun_elsewhere_leaves_the_slider_it_crosses_alone() {
        let mut cx = TestAppContext::single();
        let (host, cx) = cx.add_window_view(|_, _| Host { value: 0.0 });

        cx.simulate_mouse_down(place_of(2.0, 200.0), MouseButton::Left, Modifiers::none());
        drag_to(place_of(6.0, 0.0), cx);

        assert_eq!(host.read_with(cx, |host, _| host.value), 0.0);
    }

    #[test]
    fn a_slider_whose_release_was_never_heard_stops_at_the_next_move() {
        let mut cx = TestAppContext::single();
        let (host, cx) = cx.add_window_view(|_, _| Host { value: 0.0 });

        cx.simulate_mouse_down(place_of(2.0, 0.0), MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(place_of(4.0, 0.0), None, Modifiers::none());
        drag_to(place_of(8.0, 0.0), cx);

        assert_eq!(host.read_with(cx, |host, _| host.value), 2.0);
    }

    #[test]
    fn a_click_picks_the_nearest_whole_step_and_the_ends_hold() {
        let range = 9.0..=24.0;
        let width = 100.0 + KNOB_WIDTH;
        assert_eq!(value_at(KNOB_WIDTH / 2.0, 0.0, width, &range), 9.0);
        assert_eq!(value_at(-50.0, 0.0, width, &range), 9.0);
        assert_eq!(value_at(500.0, 0.0, width, &range), 24.0);
        assert_eq!(value_at(KNOB_WIDTH / 2.0 + 50.0, 0.0, width, &range), 17.0);
    }

    #[test]
    fn a_step_from_either_end_stays_in_the_range() {
        let range = 9.0..=24.0;
        assert_eq!(stepped(12.0, 1.0, &range), 13.0);
        assert_eq!(stepped(24.0, 1.0, &range), 24.0);
        assert_eq!(stepped(9.0, -1.0, &range), 9.0);
    }

    #[test]
    fn the_knob_sits_at_its_share_of_the_range() {
        assert_eq!(share_of(9.0, &(9.0..=24.0)), 0.0);
        assert_eq!(share_of(24.0, &(9.0..=24.0)), 1.0);
        assert_eq!(share_of(5.0, &(5.0..=5.0)), 0.0);
    }
}
