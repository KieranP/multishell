//! What only a screen reader meets: drawn text it can read, and buttons the
//! window does not draw. See Docs/design/appearance/screen-reader.md.

use gpui::accesskit::Live;
use gpui::{
    AccessibleAction, App, Div, ElementId, Role, SharedString, Stateful, Window, div, prelude::*,
    px,
};

pub(crate) trait ScreenReaderText: StatefulInteractiveElement + Sized {
    /// GPUI leaves drawn text out of what a screen reader is given.
    fn reads_as(self, text: impl Into<SharedString>) -> Self {
        self.role(Role::Label).aria_value(text)
    }
}

impl<E: StatefulInteractiveElement> ScreenReaderText for E {}

/// Text both drawn and read. Blank, it is no stop for a reader.
pub(crate) fn read_text(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Stateful<Div> {
    let text = text.into();
    div()
        .id(id)
        .when(!text.trim().is_empty(), |drawn| {
            drawn.reads_as(text.clone())
        })
        .child(text)
}

/// Text heading a table or a list, which a reader can step between. Blank, it is no stop.
pub(crate) fn heading_text(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
) -> Stateful<Div> {
    let text = text.into();
    div()
        .id(id)
        .when(!text.trim().is_empty(), |drawn| {
            drawn.role(Role::Heading).aria_label(text.clone())
        })
        .child(text)
}

/// A control shown dimmed, which takes no press.
pub(crate) trait DisabledControl: StatefulInteractiveElement + Sized {
    fn reads_as_disabled(self) -> Self {
        self.a11y_synthetic_children(|it| it.parent_node().set_disabled())
    }
}

impl<E: StatefulInteractiveElement> DisabledControl for E {}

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

/// Said as it appears and each time `text` differs, wherever the reader is; under
/// another `id` it is said again.
pub(crate) fn announcement(id: impl Into<ElementId>, text: String) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .size(px(1.0))
        .reads_as(text)
        .a11y_synthetic_children(|node| node.parent_node().set_live(Live::Polite))
}
