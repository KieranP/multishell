//! What a layer over GPUI's own is placed and coloured by.

use gpui::{Bounds, Hsla, Pixels, Rgba};
use objc2::rc::Retained;
use objc2_app_kit::NSColor;
use objc2_core_graphics::CGColor;
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::CATransaction;

use crate::native_window::points;

/// A layer's changes slide to their new values unless told not to.
pub(crate) fn without_easing(change: impl FnOnce()) {
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    change();
    CATransaction::commit();
}

pub(crate) fn native_rect(bounds: Bounds<Pixels>) -> NSRect {
    NSRect::new(
        NSPoint::new(points(bounds.origin.x), points(bounds.origin.y)),
        NSSize::new(points(bounds.size.width), points(bounds.size.height)),
    )
}

/// In a layer as tall as the window whose `y` counts up from its bottom.
pub(crate) fn rect_from_bottom(bounds: Bounds<Pixels>, window_height: Pixels) -> NSRect {
    let mut rect = native_rect(bounds);
    rect.origin.y = points(window_height) - rect.origin.y - rect.size.height;
    rect
}

pub(crate) fn layer_color(color: Hsla) -> Retained<CGColor> {
    let Rgba { r, g, b, a } = color.into();
    let [red, green, blue, alpha] = [r, g, b, a].map(f64::from);
    NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, alpha).CGColor()
}
