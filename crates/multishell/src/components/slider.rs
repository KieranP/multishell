//! A knob dragged along a track through whole steps, a dot under each, as
//! AppKit's slider with tick marks draws; GPUI has none.

use std::cell::Cell;
use std::ops::RangeInclusive;
use std::rc::Rc;

use gpui::accesskit::ActionData;
use gpui::{
    AccessibleAction, App, Bounds, Div, ElementId, Hsla, MouseButton, Pixels, Point, Role,
    SharedString, Stateful, Window, canvas, div, prelude::*, px, relative,
};

const HEIGHT: f32 = 20.0;
const TRACK_HEIGHT: f32 = 6.0;
const KNOB_WIDTH: f32 = 20.0;
const KNOB_HEIGHT: f32 = 16.0;
const DOT_SIDE: f32 = 2.0;
/// From the middle of the track to a dot's top.
const DOT_DROP: f32 = 6.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct SliderColors {
    pub(crate) track: Hsla,
    pub(crate) filled: Hsla,
    pub(crate) knob: Hsla,
    pub(crate) tick: Hsla,
}

/// What the slider sets a value to, `range` stepping by one.
pub(crate) type SliderChange = Rc<dyn Fn(f64, &mut Window, &mut App)>;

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

pub(crate) fn slider(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: f64,
    range: RangeInclusive<f64>,
    colors: SliderColors,
    on_change: SliderChange,
) -> Stateful<Div> {
    let bounds: Rc<Cell<Option<Bounds<Pixels>>>> = Rc::new(Cell::new(None));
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
    let measured = bounds.clone();
    let set = move |position: Point<Pixels>, window: &mut Window, cx: &mut App| {
        if let Some(bounds) = measured.get() {
            let left = f32::from(bounds.origin.x);
            let width = f32::from(bounds.size.width);
            on_change(
                value_at(f32::from(position.x), left, width, &range),
                window,
                cx,
            );
        }
    };
    let set = Rc::new(set);
    let on_down = set.clone();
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
        .relative()
        .w_full()
        .h(px(HEIGHT))
        .child(
            canvas(
                move |element_bounds, _, _| bounds.set(Some(element_bounds)),
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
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
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            on_down(event.position, window, cx);
        })
        .on_mouse_move(move |event, window, cx| {
            if event.pressed_button == Some(MouseButton::Left) {
                set(event.position, window, cx);
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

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
