//! A few words under the pointer once it rests on a control, drawn as the
//! system's tooltip is, light or dark as the window it is in.

use std::time::Duration;

use gpui::{
    AnyView, App, Context, Hsla, IntoElement, Render, SharedString, StatefulInteractiveElement,
    Window, div, hsla, prelude::*, px,
};

use crate::appearance::{Appearance, is_window_dark};
use crate::components::window_cover::WindowCover;
use crate::metrics::HAIRLINE_THICKNESS;

/// AppKit's `toolTipsFont`, whatever the UI font size.
const TEXT_SIZE: f32 = 11.0;
/// AppKit waits about a second before a tooltip, so a pass across the
/// controls shows none.
const SHOW_DELAY: Duration = Duration::from_millis(1000);
/// GPUI places a tooltip at the pointer's tip; AppKit's sits under the arrow.
const POINTER_CLEARANCE: f32 = 18.0;
const SIDE_PADDING: f32 = 5.0;
const VERTICAL_PADDING: f32 = 2.0;
const CORNER_RADIUS: f32 = 4.0;
/// Where AppKit wraps a long tooltip.
const MAX_WIDTH: f32 = 300.0;

pub const TOOLTIP_SELECTOR: &str = "tooltip";

#[derive(Clone, Copy, Debug, PartialEq)]
struct TooltipColors {
    background: Hsla,
    border: Hsla,
    text: Hsla,
}

/// AppKit's tooltip colours for each appearance.
fn tooltip_colors(is_dark: bool) -> TooltipColors {
    if is_dark {
        TooltipColors {
            background: hsla(0.0, 0.0, 0.17, 1.0),
            border: hsla(0.0, 0.0, 1.0, 0.15),
            text: hsla(0.0, 0.0, 1.0, 0.85),
        }
    } else {
        TooltipColors {
            background: hsla(0.0, 0.0, 0.96, 1.0),
            border: hsla(0.0, 0.0, 0.0, 0.12),
            text: hsla(0.0, 0.0, 0.0, 0.85),
        }
    }
}

fn colors_in(window: &Window, cx: &App) -> TooltipColors {
    tooltip_colors(is_window_dark(window, cx))
}

fn shows_tooltip(text: &str) -> bool {
    !text.trim().is_empty()
}

struct Tooltip {
    text: SharedString,
}

impl Render for Tooltip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = colors_in(window, cx);
        let appearance = cx.global::<Appearance>();
        div()
            .id("tooltip")
            .pt(px(POINTER_CLEARANCE))
            .child(WindowCover)
            .child(
                div()
                    .debug_selector(|| TOOLTIP_SELECTOR.to_owned())
                    .max_w(px(MAX_WIDTH))
                    .px(px(SIDE_PADDING))
                    .py(px(VERTICAL_PADDING))
                    .rounded(px(CORNER_RADIUS))
                    .border(px(HAIRLINE_THICKNESS))
                    .border_color(colors.border)
                    .bg(colors.background)
                    .shadow_sm()
                    .font_family(appearance.ui_font_family.clone())
                    .text_size(px(TEXT_SIZE))
                    .text_color(colors.text)
                    .child(
                        div()
                            .debug_selector(|| format!("tooltip {}", self.text))
                            .child(self.text.clone()),
                    ),
            )
    }
}

fn build(text: SharedString) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |_, cx| {
        let text = text.clone();
        cx.new(|_| Tooltip { text }).into()
    }
}

/// `.with_tooltip(text)` on any element with an id.
pub trait WithTooltip: StatefulInteractiveElement + Sized {
    fn with_tooltip(self, text: impl Into<SharedString>) -> Self {
        let text = text.into();
        if !shows_tooltip(&text) {
            return self;
        }
        self.tooltip(build(text)).tooltip_show_delay(SHOW_DELAY)
    }
}

impl<E: StatefulInteractiveElement> WithTooltip for E {}

#[cfg(test)]
mod tests {
    use gpui::{Empty, TestAppContext};

    use super::*;
    use crate::appearance::{draw_window_in_theme, set_default_appearance_for_test};

    #[test]
    fn blank_text_shows_no_tooltip() {
        assert!(!shows_tooltip(""));
        assert!(!shows_tooltip("  "));
        assert!(shows_tooltip("Close Tab"));
    }

    #[test]
    fn a_dark_theme_darkens_the_tooltips_of_its_own_window_and_no_other() {
        let mut cx = TestAppContext::single();
        cx.update(set_default_appearance_for_test);
        assert!(cx.read(|cx| cx.global::<Appearance>().theme.is_dark()));
        let (_, cx) = cx.add_window_view(|_, _| Empty);

        let under_the_system = cx.update(|window, cx| colors_in(window, cx));
        let under_the_theme = cx.update(|window, cx| {
            draw_window_in_theme(window, cx);
            colors_in(window, cx)
        });

        assert_eq!(under_the_system, tooltip_colors(false));
        assert_eq!(under_the_theme, tooltip_colors(true));
    }

    #[test]
    fn a_dark_tooltip_has_light_text_and_a_light_one_dark() {
        let dark = tooltip_colors(true);
        let light = tooltip_colors(false);
        assert!(dark.background.l < 0.5 && dark.text.l > 0.5);
        assert!(light.background.l > 0.5 && light.text.l < 0.5);
    }
}
