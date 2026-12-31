//! Rows that scroll, following the field or control the keyboard comes to.

use gpui::{App, Bounds, Div, Pixels, ScrollHandle, Window, point, px};

/// Around a field scrolled into view: its box's padding and border, and a little air.
const REVEAL_MARGIN: f32 = 8.0;

/// `rows` are what `scroll` tracks the scrolling of.
pub fn revealing_the_focused(rows: Div, scroll: &ScrollHandle) -> Div {
    let scroll = scroll.clone();
    rows.on_children_prepainted(move |_, window, cx| {
        if let Some(focused) = window.take_autoscroll() {
            reveal(focused, &scroll, window, cx);
        }
    })
}

/// The rows are laid out by then, so the scroll shows in the next frame.
fn reveal(focused: Bounds<Pixels>, scroll: &ScrollHandle, window: &mut Window, cx: &mut App) {
    let shown = scroll.bounds();
    let margin = px(REVEAL_MARGIN);
    let below = focused.bottom() + margin - shown.bottom();
    let above = shown.top() + margin - focused.top();
    let moved = if below > px(0.0) {
        -below
    } else if above > px(0.0) {
        above
    } else {
        return;
    };
    let offset = scroll.offset();
    let y = (offset.y + moved).clamp(-scroll.max_offset().y, px(0.0));
    if y != offset.y {
        scroll.set_offset(point(offset.x, y));
        window.defer(cx, |window, _| window.refresh());
    }
}
