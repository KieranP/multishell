//! The system's spinner, for work under way that is no terminal's state: eight
//! spokes that fade behind the one in front. See docs/design/appearance/window-chrome.md.

use std::time::Duration;

use gpui::{
    AnyElement, Div, Role, SharedString, Stateful, TimedTransformation, Transformation, div,
    prelude::*, px, svg,
};

use crate::components::moving_glyph::TIMED_MOTION_FRAMES_PER_SECOND;
use crate::components::system_colors::ink;
use crate::icons::Icon;
use crate::theme::Theme;

/// AppKit's own, read from its animation on macOS 27.
const PERIOD: Duration = Duration::from_millis(800);

/// AppKit's mini spinner, one size at every UI font.
pub const MINI_SPINNER_SIDE: f32 = 10.0;
/// AppKit's small spinner, one size at every UI font.
pub const SMALL_SPINNER_SIDE: f32 = 16.0;

pub fn progress_spinner(theme: &Theme, side: f32) -> AnyElement {
    svg()
        .flex_none()
        .path(Icon::Spinner.path())
        .size(px(side))
        .text_color(ink(theme.is_dark()))
        .with_timed_transformation(
            TimedTransformation::rotation(PERIOD, Transformation::default())
                .with_max_fps(TIMED_MOTION_FRAMES_PER_SECOND),
        )
        .into_any_element()
}

/// Named for a screen reader where nothing round it says what is under way.
pub fn named_progress_spinner(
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
