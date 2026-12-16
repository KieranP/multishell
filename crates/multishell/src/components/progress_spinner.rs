//! The system's spinner, for work under way that is no terminal's state: eight
//! spokes that fade behind the one in front. See Docs/design/appearance/window-chrome.md.

use std::time::Duration;

use gpui::{
    AnyElement, Div, Role, SharedString, Stateful, TimedTransformation, Transformation, black, div,
    prelude::*, px, svg, white,
};

use crate::icons::Icon;
use crate::theme::Theme;

/// AppKit's own, read from its animation on macOS 27.
const PERIOD: Duration = Duration::from_millis(800);

pub(crate) fn progress_spinner(theme: &Theme, side: f32) -> AnyElement {
    svg()
        .flex_none()
        .path(Icon::Spinner.path())
        .size(px(side))
        .text_color(if theme.is_dark() { white() } else { black() })
        .with_timed_transformation(TimedTransformation::rotation(
            PERIOD,
            Transformation::default(),
        ))
        .into_any_element()
}

/// Named for a screen reader where nothing round it says what is under way.
pub(crate) fn named_progress_spinner(
    id: &'static str,
    label: impl Into<SharedString>,
    theme: &Theme,
    side: f32,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::ProgressIndicator)
        .aria_label(label)
        .child(progress_spinner(theme, side))
}
