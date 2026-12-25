//! A plain rectangle over the window that comes and goes with no frame of GPUI's, as a blinking
//! cursor does. See docs/design/terminals/drawing.md.

use gpui::{Bounds, Hsla, Pixels, Window};

#[cfg(all(target_os = "macos", any(test, not(feature = "test-support"))))]
#[cfg_attr(
    test,
    expect(dead_code, reason = "a test has no window to add a layer to")
)]
mod core_animation;
#[cfg(feature = "test-support")]
mod fake;

#[cfg(all(target_os = "macos", not(feature = "test-support")))]
pub use core_animation::CompositedRectangle;
#[cfg(feature = "test-support")]
pub use fake::{CompositedRectangle, composited_rectangles_for_test};
#[cfg(all(target_os = "linux", not(feature = "test-support")))]
pub use linux::CompositedRectangle;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedRectangle {
    pub bounds: Bounds<Pixels>,
    pub color: Hsla,
    /// AppKit counts up from the window's bottom.
    window_height: Pixels,
}

impl PlacedRectangle {
    pub fn new(bounds: Bounds<Pixels>, color: Hsla, window: &Window) -> Self {
        Self {
            bounds,
            color,
            window_height: window.viewport_size().height,
        }
    }
}

#[cfg(all(target_os = "linux", not(feature = "test-support")))]
mod linux {
    use gpui::{App, Window};

    use super::PlacedRectangle;

    /// Neither X11 nor Wayland draws over a window for its app.
    pub enum CompositedRectangle {}

    impl CompositedRectangle {
        pub fn hidden(_: PlacedRectangle, _: &Window, _: &mut App) -> Option<Self> {
            None
        }

        pub fn place(&self) -> PlacedRectangle {
            match *self {}
        }

        pub fn set_shown(&self, _: bool) {
            match *self {}
        }
    }
}
