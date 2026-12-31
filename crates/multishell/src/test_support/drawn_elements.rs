//! What a test finds by its debug selector: where it is drawn, and a click on it.

use gpui::{Bounds, Modifiers, Pixels, VisualTestContext};

pub(crate) fn bounds_of(selector: &str, cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    cx.debug_bounds(selector.to_owned().leak())
}

#[track_caller]
pub(crate) fn click(selector: &str, cx: &mut VisualTestContext) {
    let target = bounds_of(selector, cx).expect(selector);
    cx.simulate_click(target.center(), Modifiers::none());
    cx.run_until_parked();
}
