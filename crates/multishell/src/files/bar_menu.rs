//! Where the menus open whose buttons a file tab's bar and the All changes bar end in.

use gpui::{App, Div, Window, div, prelude::*, px};
use multishell_ui::components::context_menu::{
    ContextMenuColors, ContextMenuItem, MenuPlacement, context_menu,
};
use multishell_ui::metrics::{HEADER_GLYPH_BUTTON_SIDE, Metrics};
use multishell_ui::theme::Theme;

use super::bar_parts::{BAR_SPACING, BAR_TRAILING};

pub(super) const MENU_BUTTON_SIDE: f32 = HEADER_GLYPH_BUTTON_SIDE;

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
