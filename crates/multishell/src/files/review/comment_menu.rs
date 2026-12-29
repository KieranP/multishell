//! Comment on Lines… in the text's menu: the way to a comment without the
//! gutter's +, which neither the keyboard nor VoiceOver reaches.

use gpui::{ClickEvent, Context};
use multishell_ui::components::context_menu::ContextMenuItem;

use super::card_host::HostsReviewCards;
use super::line_selection::LineSelection;
use crate::files::text_menu::TextMenu;
use crate::words::t;

/// The item for the `picked` lines of the file at its path, none without any.
pub(crate) fn comment_items<V: HostsReviewCards>(
    picked: Option<(LineSelection, String)>,
    menu_of: fn(&mut V) -> &mut Option<TextMenu>,
    cx: &Context<V>,
) -> Vec<ContextMenuItem> {
    let Some((lines, path)) = picked else {
        return Vec::new();
    };
    let comment = cx.listener(move |view: &mut V, _: &ClickEvent, window, cx| {
        *menu_of(view) = None;
        view.write_comment(lines.clone(), &path, window, cx);
        cx.notify();
    });
    vec![
        ContextMenuItem::new(t!("review-comment-on-lines"), comment),
        ContextMenuItem::Separator,
    ]
}
