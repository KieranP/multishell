use gpui::{App, Window};
use objc2::rc::Retained;
use objc2_quartz_core::CALayer;

use super::PlacedRectangle;
use crate::layers_over_window::{layer_color, native_rect, rect_from_bottom, without_easing};
use crate::native_window::drawn_layer;

pub struct CompositedRectangle {
    layer: Retained<CALayer>,
    place: PlacedRectangle,
}

impl CompositedRectangle {
    /// `None` where the window has no layer to add one to.
    pub fn hidden(place: PlacedRectangle, window: &Window, _: &mut App) -> Option<Self> {
        let drawn = drawn_layer(window)?;
        let layer = CALayer::layer();
        without_easing(|| {
            layer.setFrame(match drawn.contentsAreFlipped() {
                true => native_rect(place.bounds),
                false => rect_from_bottom(place.bounds, place.window_height),
            });
            layer.setBackgroundColor(Some(&layer_color(place.color)));
            layer.setHidden(true);
            drawn.addSublayer(&layer);
        });
        Some(Self { layer, place })
    }

    pub fn place(&self) -> PlacedRectangle {
        self.place
    }

    pub fn set_shown(&self, is_shown: bool) {
        without_easing(|| self.layer.setHidden(!is_shown));
    }
}

impl Drop for CompositedRectangle {
    fn drop(&mut self) {
        without_easing(|| self.layer.removeFromSuperlayer());
    }
}
