//! A click on what a test finds by its debug selector.

use gpui::{Modifiers, VisualTestContext};

#[track_caller]
pub(crate) fn click(selector: &str, cx: &mut VisualTestContext) {
    let target = cx.debug_bounds(Box::leak(selector.to_owned().into_boxed_str()));
    cx.simulate_click(target.expect(selector).center(), Modifiers::none());
    cx.run_until_parked();
}
