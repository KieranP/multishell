//! A glyph as a button, its square filled and its glyph lit on hover.

use gpui::{App, Div, Hsla, Role, SharedString, Stateful, Window, div, prelude::*, px, svg};

use super::keyboard_control::KeyboardControl;
use super::title_bar::TitleBarElement;
use super::tooltip::WithTooltip;
use crate::icons::Icon;
use crate::metrics::{GLYPH_BUTTON_CORNER_RADIUS, HEADER_GLYPH_BUTTON_SIDE, HEADER_GLYPH_SIDE};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};

#[derive(Clone, Copy, Debug)]
pub struct GlyphButtonColors {
    pub glyph: Hsla,
    pub hovered_glyph: Hsla,
    pub hover_fill: Hsla,
}

impl GlyphButtonColors {
    pub fn of(theme: &Theme, section: InterfaceSection) -> GlyphButtonColors {
        let color = |key| theme.interface_color(key, section);
        GlyphButtonColors {
            glyph: color(InterfaceColorKey::TextSecondary),
            hovered_glyph: color(InterfaceColorKey::Text),
            hover_fill: color(InterfaceColorKey::Fill),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct GlyphButtonSize {
    pub side: f32,
    pub glyph_side: f32,
    /// How thick the glyph's lines are; `None` for the icon's own share of it.
    pub line_width: Option<f32>,
}

/// One a panel's header carries. The caller adds the tooltip, which may name keys
/// that `label` leaves out.
pub fn glyph_button(
    id: impl Into<SharedString>,
    icon: Icon,
    label: impl Into<SharedString>,
    colors: GlyphButtonColors,
) -> Stateful<Div> {
    let size = GlyphButtonSize {
        side: HEADER_GLYPH_BUTTON_SIDE,
        glyph_side: HEADER_GLYPH_SIDE,
        line_width: None,
    };
    sized_glyph_button(id, icon, size, colors)
        .keeps_clicks_from_title_bar()
        .role(Role::Button)
        .aria_label(label.into())
}

/// One that opens a menu: lit while it is open, and then with no tooltip over it.
pub fn glyph_menu_button(
    id: impl Into<SharedString>,
    icon: Icon,
    label: impl Into<SharedString>,
    is_open: bool,
    colors: GlyphButtonColors,
    toggle: impl Fn(&(), &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let label = label.into();
    glyph_button(id, icon, label.clone(), colors)
        .aria_expanded(is_open)
        .map(|button| match is_open {
            true => button.bg(colors.hover_fill),
            false => button.with_tooltip(label),
        })
        .on_menu_press_or_key(toggle)
}

/// The button alone, for a caller to give its role and name. `id` names it and
/// its hover group.
pub fn sized_glyph_button(
    id: impl Into<SharedString>,
    icon: Icon,
    size: GlyphButtonSize,
    colors: GlyphButtonColors,
) -> Stateful<Div> {
    let id: SharedString = id.into();
    let path = match size.line_width {
        Some(line_width) => icon.path_in_lines_of(line_width, size.glyph_side),
        None => icon.path().into(),
    };
    div()
        .id(id.clone())
        .group(id.clone())
        .debug_selector({
            let id = id.clone();
            move || id.to_string()
        })
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(size.side))
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .hover(move |button| button.bg(colors.hover_fill))
        .child(
            svg()
                .debug_selector({
                    let id = id.clone();
                    move || format!("{id} glyph")
                })
                .path(path)
                .w(px(size.glyph_side * icon.aspect_ratio()))
                .h(px(size.glyph_side))
                .text_color(colors.glyph)
                .group_hover(id, move |glyph| glyph.text_color(colors.hovered_glyph)),
        )
        .reached_by_tab_alone(GLYPH_BUTTON_CORNER_RADIUS)
}
