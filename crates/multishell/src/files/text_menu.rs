//! The menu a right click on a file's text opens, in its tab and in All changes.

use gpui::{AnyElement, Context, Pixels, Point};
use multishell_ui::components::context_menu::{
    ContextMenuColors, ContextMenuItem, MenuPlacement, context_menu, dismissing,
};
use multishell_ui::metrics::Metrics;
use multishell_ui::theme::Theme;

use crate::words::t;

/// Where the click that opened it fell, in the window.
pub(super) type TextMenu = Point<Pixels>;

pub(super) fn text_menu_items<V: 'static>(
    can_copy: bool,
    copy: fn(&mut V, &mut Context<V>),
    menu_of: fn(&mut V) -> &mut Option<TextMenu>,
    cx: &Context<V>,
) -> Vec<ContextMenuItem> {
    let copying = cx.listener(move |view: &mut V, _, _, cx| {
        *menu_of(view) = None;
        copy(view, cx);
        cx.notify();
    });
    vec![ContextMenuItem::new(t!("action-copy"), copying).disabled(!can_copy)]
}

pub(super) fn text_menu<V: 'static>(
    menu: TextMenu,
    items: Vec<ContextMenuItem>,
    menu_of: fn(&mut V) -> &mut Option<TextMenu>,
    theme: &Theme,
    metrics: Metrics,
    cx: &Context<V>,
) -> AnyElement {
    context_menu(
        MenuPlacement::At(menu),
        items,
        ContextMenuColors::of(theme),
        metrics.body_size(),
        dismissing(menu, menu_of, cx),
    )
}
