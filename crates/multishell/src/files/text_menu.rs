//! The menu a right click on a file's text opens, in its tab and in All changes.

use gpui::{Context, Pixels, Point};
use multishell_ui::components::context_menu::ContextMenuItem;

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
