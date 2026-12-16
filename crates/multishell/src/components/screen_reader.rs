//! What only a screen reader meets: drawn text it can read, and buttons the
//! window does not draw. See Docs/design/appearance/screen-reader.md.

use gpui::accesskit::Live;
use gpui::{AccessibleAction, App, Div, Role, SharedString, Stateful, Window, div, prelude::*, px};

pub(crate) trait ScreenReaderText: StatefulInteractiveElement + Sized {
    /// GPUI leaves drawn text out of what a screen reader is given.
    fn reads_as(self, text: impl Into<SharedString>) -> Self {
        self.role(Role::Label).aria_value(text)
    }
}

impl<E: StatefulInteractiveElement> ScreenReaderText for E {}

/// A point wide down its row's leading edge, as a reader asked what is under the
/// pointer answers with a row's children before the row.
pub(crate) fn undrawn_button(
    id: &'static str,
    label: String,
    press: impl Fn(&(), &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || format!("undrawn {id}"))
        .absolute()
        .top_0()
        .bottom_0()
        .left_0()
        .w(px(1.0))
        .role(Role::Button)
        .aria_label(label)
        .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
            press(&(), window, cx);
        })
}

/// Said as it appears and each time `text` differs, wherever the reader is.
pub(crate) fn announcement(id: &'static str, text: String) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .size(px(1.0))
        .reads_as(text)
        .a11y_synthetic_children(|node| node.parent_node().set_live(Live::Polite))
}
