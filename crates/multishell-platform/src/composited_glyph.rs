//! A small stroked glyph that moves with no frame of the app's: the system's compositor turns
//! or fades it over the window. See docs/design/appearance/moving-glyphs.md.

use std::time::Duration;

use gpui::{Bounds, Hsla, Pixels};

#[cfg(all(target_os = "macos", any(test, not(feature = "test-support"))))]
#[cfg_attr(
    test,
    expect(dead_code, reason = "a test has no window to add a layer to")
)]
mod core_animation;
#[cfg(feature = "test-support")]
mod fake;

#[cfg(all(target_os = "macos", not(feature = "test-support")))]
pub use core_animation::CompositedGlyph;
#[cfg(feature = "test-support")]
pub use fake::{CompositedGlyph, composited_glyphs_for_test};
#[cfg(all(target_os = "linux", not(feature = "test-support")))]
pub use linux::CompositedGlyph;

/// Arcs of one circle, every length a share of the glyph's side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlyphStroke {
    /// Each from one share of a turn to another, clockwise from the top.
    pub arcs: &'static [(f32, f32)],
    /// To the middle of the line.
    pub radius: f32,
    pub width: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GlyphMotion {
    /// Clockwise, once in each period.
    Turning { period: Duration },
    /// To `faintest` and back in each period.
    Fading { period: Duration, faintest: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedGlyph {
    pub stroke: GlyphStroke,
    /// Square, in the window.
    pub bounds: Bounds<Pixels>,
    /// What of the window the glyph may show in, as in a list that scrolls.
    pub clip: Bounds<Pixels>,
    pub color: Hsla,
}

#[cfg(all(target_os = "linux", not(feature = "test-support")))]
mod linux {
    use gpui::{App, Window};

    use super::{GlyphMotion, PlacedGlyph};

    /// Neither X11 nor Wayland moves part of a window for its app.
    pub enum CompositedGlyph {}

    impl CompositedGlyph {
        pub fn new(_: GlyphMotion, _: &Window, _: &mut App) -> Option<Self> {
            None
        }

        pub fn show(&self, _: PlacedGlyph, _: &Window) {
            match *self {}
        }

        pub fn hide(&self) {
            match *self {}
        }
    }
}
