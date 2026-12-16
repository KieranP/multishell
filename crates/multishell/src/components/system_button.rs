//! A push button drawn as AppKit's own, where the Swift app left one to the
//! system in a themed area. Its sizes and colours were measured from AppKit's.

use gpui::{
    Div, ElementId, Hsla, Role, SharedString, Stateful, Window, black, div, prelude::*, px, svg,
    white,
};

use super::system_colors::system_blue;
use crate::icons::Icon;
use crate::theme::Theme;

const HEIGHT: f32 = 24.0;
const SIDE_PADDING: f32 = 12.0;
const CORNER_RADIUS: f32 = 6.0;
const TEXT_SIZE: f32 = 13.0;
const GLYPH_GAP: f32 = 8.0;
const FILL_OPACITY: f32 = 0.08;
const TEXT_OPACITY: f32 = 0.85;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SystemButtonStyle {
    Plain,
    /// The answer a view expects.
    Prominent,
}

#[derive(Debug, PartialEq)]
struct SystemButtonColors {
    fill: Hsla,
    text: Hsla,
}

/// Blue only in the window with the keyboard, as AppKit draws one.
fn system_button_colors(
    style: SystemButtonStyle,
    is_dark: bool,
    is_window_active: bool,
) -> SystemButtonColors {
    if style == SystemButtonStyle::Prominent && is_window_active {
        return SystemButtonColors {
            fill: system_blue(is_dark),
            text: white(),
        };
    }
    let ink = if is_dark { white() } else { black() };
    SystemButtonColors {
        fill: ink.opacity(FILL_OPACITY),
        text: ink.opacity(TEXT_OPACITY),
    }
}

/// Its id finds it in a test too.
pub(crate) fn system_button(
    id: &'static str,
    label: impl Into<SharedString>,
    glyph: Option<Icon>,
    style: SystemButtonStyle,
    theme: &Theme,
    window: &Window,
) -> Stateful<Div> {
    let label = label.into();
    let colors = system_button_colors(style, theme.is_dark(), window.is_window_active());
    let glyph = glyph.map(|icon| {
        svg()
            .flex_none()
            .path(icon.path())
            .size(px(TEXT_SIZE))
            .text_color(colors.text)
    });
    div()
        .id(ElementId::from(id))
        .debug_selector(|| id.to_owned())
        .role(Role::Button)
        .aria_label(label.clone())
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(GLYPH_GAP))
        .h(px(HEIGHT))
        .px(px(SIDE_PADDING))
        .rounded(px(CORNER_RADIUS))
        .whitespace_nowrap()
        .bg(colors.fill)
        .text_size(px(TEXT_SIZE))
        .text_color(colors.text)
        .children(glyph)
        .child(label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prominent_button_is_blue_in_the_active_window_and_plain_in_any_other() {
        for is_dark in [false, true] {
            let colors = |style, is_active| system_button_colors(style, is_dark, is_active);
            let plain = colors(SystemButtonStyle::Plain, true);

            let prominent = colors(SystemButtonStyle::Prominent, true);

            assert_eq!(prominent.fill, system_blue(is_dark));
            assert_eq!(prominent.text, white());
            assert_ne!(plain.fill, prominent.fill);
            assert_eq!(colors(SystemButtonStyle::Prominent, false), plain);
            assert_eq!(colors(SystemButtonStyle::Plain, false), plain);
        }
    }
}
