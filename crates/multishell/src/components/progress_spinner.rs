//! The system's spinner, for work under way that is no terminal's state: eight
//! spokes that fade behind the one in front. See Docs/design/appearance/window-chrome.md.

use std::time::Duration;

use gpui::{
    AnyElement, IntoElement, Styled, TimedTransformation, Transformation, black, px, svg, white,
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
