//! The menu buttons a file tab's bar and the All changes bar end in, and where
//! their menus open.

use gpui::{AnyElement, App, Div, Role, SharedString, Window, div, prelude::*, px, svg};

use super::file_tab_view::{BAR_SPACING, BAR_TRAILING};
use crate::components::context_menu::{
    ContextMenuColors, ContextMenuItem, MenuButton, MenuPlacement, context_menu,
};
use crate::components::tooltip::WithTooltip;
use crate::icons::Icon;
use crate::metrics::{
    GLYPH_BUTTON_CORNER_RADIUS, HEADER_GLYPH_BUTTON_SIDE, HEADER_GLYPH_SIDE, Metrics,
};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};

pub(super) const MENU_BUTTON_SIDE: f32 = HEADER_GLYPH_BUTTON_SIDE;

pub(super) fn menu_button(
    id: &'static str,
    icon: Icon,
    label: String,
    is_open: bool,
    theme: &Theme,
    toggle: impl Fn(&(), &mut Window, &mut App) + 'static,
) -> AnyElement {
    let color = |key| theme.interface_color(key, InterfaceSection::FileTab);
    let fill = color(InterfaceColorKey::Fill);
    div()
        .id(id)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(MENU_BUTTON_SIDE))
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .when(is_open, |button| button.bg(fill))
        .hover(move |button| button.bg(fill))
        .child(
            svg()
                .path(icon.path())
                .size(px(HEADER_GLYPH_SIDE))
                .text_color(color(InterfaceColorKey::TextSecondary)),
        )
        .role(Role::Button)
        .aria_label(SharedString::from(label.clone()))
        .aria_expanded(is_open)
        .when(!is_open, |button| button.with_tooltip(label))
        .on_menu_press(toggle)
        .into_any_element()
}

/// How far a menu's left edge lies from the bar's right end, under its button,
/// with `buttons_after` menu buttons between that button and the end.
pub(super) fn menu_right_inset(buttons_after: usize) -> f32 {
    BAR_TRAILING + MENU_BUTTON_SIDE + buttons_after as f32 * (BAR_SPACING + MENU_BUTTON_SIDE)
}

/// Drawn at the top of what the bar stands over, as the bar clips what
/// overflows it.
pub(super) fn open_menu(
    items: Vec<ContextMenuItem>,
    buttons_after: usize,
    theme: &Theme,
    metrics: Metrics,
    dismiss: impl Fn(&mut Window, &mut App) + 'static,
) -> Div {
    div()
        .absolute()
        .top_0()
        .right(px(menu_right_inset(buttons_after)))
        .child(context_menu(
            MenuPlacement::InPlace,
            items,
            ContextMenuColors::of(theme),
            metrics.body_size(),
            dismiss,
        ))
}
