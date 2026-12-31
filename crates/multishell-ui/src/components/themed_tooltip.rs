//! A word hung under a control the pointer rests on, in its area's theme,
//! where `tooltip.rs` draws the system's at the pointer.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Anchor, Animation, AnimationExt, Bounds, BoxShadow, Context, Div, Hsla, IntoElement, Pixels,
    Render, SharedString, Stateful, Window, anchored, black, canvas, div, point, prelude::*, px,
};

use super::tooltip::TOOLTIP_SELECTOR;
use crate::appearance::Appearance;
use crate::components::window_cover::WindowCover;
use crate::fonts::MEDIUM_WEIGHT;
use crate::metrics::{FLOATING_WINDOW_MARGIN, GLYPH_BUTTON_CORNER_RADIUS, HAIRLINE_THICKNESS};
use crate::sized_text::SizedText;

/// Long enough that sweeping across a row of controls shows none.
const SHOW_DELAY: Duration = Duration::from_millis(400);
const FADE_IN: Duration = Duration::from_millis(120);
/// Between the anchor's foot and the tooltip's top.
const GAP: f32 = 4.0;
const SIDE_PADDING: f32 = 8.0;
const VERTICAL_PADDING: f32 = 4.0;

#[derive(Clone, Copy, Debug)]
pub struct ThemedTooltipColors {
    pub background: Hsla,
    pub border: Hsla,
    pub text: Hsla,
}

/// Where the element a tooltip hangs under was last laid out.
#[derive(Clone, Default)]
pub(super) struct TooltipAnchor(Rc<Cell<Bounds<Pixels>>>);

impl TooltipAnchor {
    /// Draws nothing. Its parent is the anchor, and must be `relative`.
    pub(super) fn measure(&self) -> impl IntoElement + use<> {
        let place = self.0.clone();
        canvas(move |bounds, _, _| place.set(bounds), |_, _, _, _| {})
            .absolute()
            .top_0()
            .left_0()
            .size_full()
    }
}

#[derive(Clone)]
struct ThemedTooltip {
    anchor: TooltipAnchor,
    text: SharedString,
    colors: ThemedTooltipColors,
}

impl Render for ThemedTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let appearance = cx.global::<Appearance>();
        let text_size = appearance.metrics.caption();
        let text = self.text.clone();
        let label = div()
            .debug_selector(|| TOOLTIP_SELECTOR.to_owned())
            .flex_none()
            .whitespace_nowrap()
            .px(px(SIDE_PADDING))
            .py(px(VERTICAL_PADDING))
            .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
            .border(px(HAIRLINE_THICKNESS))
            .border_color(self.colors.border)
            .bg(self.colors.background)
            .shadow(vec![
                BoxShadow::new(px(0.0), px(2.0), black().opacity(0.25)).blur_radius(px(6.0)),
            ])
            .font_family(appearance.ui_font_family.clone())
            .font_weight(MEDIUM_WEIGHT)
            .sized_text(text_size)
            .text_color(self.colors.text)
            .child(
                div()
                    .debug_selector(|| format!("tooltip {text}"))
                    .child(text),
            );
        let fade_in = Animation::new(FADE_IN).with_easing(ease_out);
        let foot = self.anchor.0.get().bottom_center();
        div().id("tooltip").child(WindowCover).child(
            anchored()
                .position(foot + point(px(0.0), px(GAP)))
                .anchor(Anchor::TopCenter)
                .snap_to_window_with_margin(px(FLOATING_WINDOW_MARGIN))
                .child(label.with_animation("fade-in", fade_in, Div::opacity)),
        )
    }
}

fn ease_out(share: f32) -> f32 {
    1.0 - (1.0 - share).powi(2)
}

/// `control` naming itself under `anchor`, which may be larger than it is.
pub(super) fn with_tooltip_under(
    control: Stateful<Div>,
    anchor: &TooltipAnchor,
    text: SharedString,
    colors: ThemedTooltipColors,
) -> Stateful<Div> {
    let tooltip = ThemedTooltip {
        anchor: anchor.clone(),
        text,
        colors,
    };
    control
        .tooltip(move |_, cx| {
            let tooltip = tooltip.clone();
            cx.new(|_| tooltip).into()
        })
        .tooltip_show_delay(SHOW_DELAY)
}

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, TestAppContext, VisualTestContext, hsla};

    use super::*;
    use crate::metrics::{DEFAULT_UI_FONT_SIZE, Metrics, text_line_height};

    const SIDE: f32 = 20.0;
    const LONG_NAME: &str = "A name far wider than the control it hangs under";

    struct TwoCorners;

    fn corner(id: &'static str) -> impl IntoElement {
        let anchor = TooltipAnchor::default();
        let colors = ThemedTooltipColors {
            background: hsla(0.3, 1.0, 0.5, 1.0),
            border: hsla(0.0, 0.0, 0.5, 1.0),
            text: hsla(0.0, 0.0, 0.0, 1.0),
        };
        let control = div().id(id).debug_selector(|| id.to_owned()).size(px(SIDE));
        div()
            .relative()
            .child(anchor.measure())
            .child(with_tooltip_under(
                control,
                &anchor,
                LONG_NAME.into(),
                colors,
            ))
    }

    impl Render for TwoCorners {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .flex()
                .justify_between()
                .items_start()
                .child(corner("left"))
                .child(corner("right"))
        }
    }

    fn tooltip_of(control: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
        let place = cx.debug_bounds(control).unwrap().center();
        cx.simulate_mouse_move(place, None, Modifiers::none());
        cx.executor().advance_clock(SHOW_DELAY);
        cx.run_until_parked();
        cx.debug_bounds(TOOLTIP_SELECTOR).unwrap()
    }

    #[test]
    fn a_name_wider_than_its_control_stays_inside_the_window_on_one_line() {
        let mut cx = TestAppContext::single();
        cx.update(crate::appearance::set_default_appearance_for_test);
        let (_, cx) = cx.add_window_view(|_, _| TwoCorners);
        cx.run_until_parked();
        let window_width = cx.update(|window, _| window.viewport_size().width);
        let line = text_line_height(Metrics::new(DEFAULT_UI_FONT_SIZE).caption());

        let left = tooltip_of("left", cx);
        let right = tooltip_of("right", cx);

        assert!(left.size.width > px(SIDE));
        assert!(f32::from(left.size.height) <= line + 2.0 * (VERTICAL_PADDING + 1.0));
        assert!((f32::from(left.left()) - FLOATING_WINDOW_MARGIN).abs() <= 1.0);
        assert!((f32::from(window_width - right.right()) - FLOATING_WINDOW_MARGIN).abs() <= 1.0);
        assert!((f32::from(right.top()) - SIDE - GAP).abs() <= 1.0);
    }
}
