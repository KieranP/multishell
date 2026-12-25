//! A push button drawn as AppKit's own, in a themed area. Its sizes and colours
//! were measured from AppKit's.

use gpui::{
    Div, ElementId, Hsla, Role, SharedString, Stateful, Window, div, prelude::*, px, svg, white,
};

use super::keyboard_control::KeyboardControl;
use super::screen_reader::DisabledControl;
use super::system_colors::{ink, system_accent, system_red};
use crate::icons::Icon;
use crate::theme::Theme;

const GLYPH_GAP: f32 = 8.0;
const FILL_OPACITY: f32 = 0.08;
const TEXT_OPACITY: f32 = 0.85;
const HELD_FILL_OPACITY: f32 = 0.17;
/// Laid over a prominent button's accent: black in a light theme, white in a dark.
const HELD_LIGHT_SHADE_OPACITY: f32 = 0.08;
const HELD_DARK_SHADE_OPACITY: f32 = 0.13;
/// Of the red under a destructive button that is not the default.
const PALE_RED_OPACITY: f32 = 0.25;
const HELD_PALE_RED_OPACITY: f32 = 0.4;
const DISABLED_FILL_OPACITY: f32 = 0.04;
const DISABLED_TEXT_OPACITY: f32 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemButtonSize {
    Regular,
    Small,
}

struct SystemButtonFace {
    height: f32,
    side_padding: f32,
    text_size: f32,
}

impl SystemButtonSize {
    fn face(self) -> SystemButtonFace {
        match self {
            SystemButtonSize::Regular => SystemButtonFace {
                height: 24.0,
                side_padding: 12.0,
                text_size: 13.0,
            },
            SystemButtonSize::Small => SystemButtonFace {
                height: 20.0,
                side_padding: 10.0,
                text_size: 11.0,
            },
        }
    }
}

const CORNER_RADIUS: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemButtonStyle {
    Plain,
    /// The answer a view expects.
    Prominent,
    /// Removes something or ends what runs.
    Destructive,
    /// That, and what Return presses.
    ProminentDestructive,
    /// Greyed, its caller giving it no click.
    Disabled,
}

#[derive(Debug, PartialEq)]
pub(super) struct SystemButtonColors {
    pub(super) fill: Hsla,
    held_fill: Hsla,
    pub(super) text: Hsla,
}

/// Filled with the accent or red only in the window with the keyboard, as AppKit draws one.
pub(super) fn system_button_colors(
    style: SystemButtonStyle,
    is_dark: bool,
    is_window_active: bool,
) -> SystemButtonColors {
    let ink = ink(is_dark);
    let shade = if is_dark {
        HELD_DARK_SHADE_OPACITY
    } else {
        HELD_LIGHT_SHADE_OPACITY
    };
    let solid = match style {
        SystemButtonStyle::Prominent if is_window_active => Some(system_accent(is_dark)),
        SystemButtonStyle::ProminentDestructive if is_window_active => Some(system_red(is_dark)),
        _ => None,
    };
    if let Some(fill) = solid {
        return SystemButtonColors {
            fill,
            held_fill: fill.blend(ink.opacity(shade)),
            text: white(),
        };
    }
    let (fill, held_fill, text) = match style {
        SystemButtonStyle::Destructive | SystemButtonStyle::ProminentDestructive => {
            let red = system_red(is_dark);
            return SystemButtonColors {
                fill: red.opacity(PALE_RED_OPACITY),
                held_fill: red.opacity(HELD_PALE_RED_OPACITY),
                text: red,
            };
        }
        SystemButtonStyle::Disabled => (
            DISABLED_FILL_OPACITY,
            DISABLED_FILL_OPACITY,
            DISABLED_TEXT_OPACITY,
        ),
        SystemButtonStyle::Plain | SystemButtonStyle::Prominent => {
            (FILL_OPACITY, HELD_FILL_OPACITY, TEXT_OPACITY)
        }
    };
    SystemButtonColors {
        fill: ink.opacity(fill),
        held_fill: ink.opacity(held_fill),
        text: ink.opacity(text),
    }
}

/// Its id finds it in a test too.
pub fn system_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    glyph: Option<Icon>,
    size: SystemButtonSize,
    style: SystemButtonStyle,
    theme: &Theme,
    window: &Window,
) -> Stateful<Div> {
    let id = id.into();
    let selector = id.to_string();
    let label = label.into();
    let face = size.face();
    let colors = system_button_colors(style, theme.is_dark(), window.is_window_active());
    let glyph = glyph.map(|icon| {
        svg()
            .flex_none()
            .path(icon.path())
            .size(px(face.text_size))
            .text_color(colors.text)
    });
    div()
        .id(ElementId::from(id))
        .debug_selector(move || selector)
        .role(Role::Button)
        .aria_label(label.clone())
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(GLYPH_GAP))
        .h(px(face.height))
        .px(px(face.side_padding))
        .rounded(px(CORNER_RADIUS))
        .whitespace_nowrap()
        .bg(colors.fill)
        .active(|held| held.bg(colors.held_fill))
        .text_size(px(face.text_size))
        .text_color(colors.text)
        .when(style == SystemButtonStyle::Disabled, |button| {
            button.reads_as_disabled()
        })
        .when(style != SystemButtonStyle::Disabled, |button| {
            button.reached_by_tab_alone(CORNER_RADIUS)
        })
        .children(glyph)
        .child(label)
}

#[cfg(test)]
mod tests {
    use super::super::filled_button::fills_through_a_press_for_test;
    use super::*;

    #[test]
    fn a_buttons_fill_deepens_while_it_is_held_and_a_disabled_ones_does_not() {
        let theme = crate::theme::default_theme();
        let ink = ink(theme.is_dark());
        let fills = |style| {
            fills_through_a_press_for_test("dismiss", move |window| {
                let size = SystemButtonSize::Regular;
                system_button("dismiss", "Dismiss", None, size, style, theme, window)
            })
        };

        let at_rest = ink.opacity(FILL_OPACITY);
        let held = ink.opacity(0.17);
        assert_eq!(fills(SystemButtonStyle::Plain), [at_rest, held, at_rest]);
        let [disabled, disabled_held, _] = fills(SystemButtonStyle::Disabled);
        assert_eq!(disabled_held, disabled);
    }

    #[test]
    fn a_prominent_button_is_filled_with_the_accent_in_the_active_window_and_plain_in_any_other() {
        for is_dark in [false, true] {
            let colors = |style, is_active| system_button_colors(style, is_dark, is_active);
            let plain = colors(SystemButtonStyle::Plain, true);

            let prominent = colors(SystemButtonStyle::Prominent, true);

            assert_eq!(prominent.fill, system_accent(is_dark));
            assert_eq!(prominent.text, white());
            assert_eq!(prominent.held_fill.l > prominent.fill.l, is_dark);
            assert_ne!(plain.fill, prominent.fill);
            assert_eq!(colors(SystemButtonStyle::Prominent, false), plain);
            assert_eq!(colors(SystemButtonStyle::Plain, false), plain);
            assert!(colors(SystemButtonStyle::Disabled, true).text.a < plain.text.a);
        }
    }

    #[test]
    fn a_destructive_button_is_solid_red_only_where_return_presses_it_in_the_active_window() {
        for is_dark in [false, true] {
            let colors = |style, is_active| system_button_colors(style, is_dark, is_active);
            let red = system_red(is_dark);

            let default = colors(SystemButtonStyle::ProminentDestructive, true);
            let other = colors(SystemButtonStyle::Destructive, true);

            assert_eq!((default.fill, default.text), (red, white()));
            assert_eq!(other.text, red);
            assert!(other.fill.a < 1.0);
            assert_eq!(
                colors(SystemButtonStyle::ProminentDestructive, false),
                other
            );
        }
    }
}
