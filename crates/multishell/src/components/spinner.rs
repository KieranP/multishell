//! A spinner standing for work under way, named for a screen reader.

use gpui::{Div, Hsla, Role, SharedString, Stateful, div, prelude::*};

use super::state_dot::{StateDotKind, state_dot};

pub(crate) fn spinner(
    id: &'static str,
    label: impl Into<SharedString>,
    color: Hsla,
    side: f32,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::ProgressIndicator)
        .aria_label(label)
        .child(state_dot(StateDotKind::OrbitingArc, color, side))
}
