//! A dashed outline over its parent, 3 pt on and 3 off as Swift's: GPUI's own
//! dashed border sets its dashes by the line's width.

use gpui::{Bounds, Hsla, IntoElement, PathBuilder, Pixels, canvas, point, prelude::*, px};

const LINE_WIDTH: f32 = 1.0;
const DASH_LENGTH: f32 = 3.0;

pub(crate) fn dashed_outline(color: Hsla, corner_radius: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let line = bounds.inset(px(LINE_WIDTH / 2.0));
            if let Some(path) = dashed_round_rectangle(line, px(corner_radius - LINE_WIDTH / 2.0)) {
                window.paint_path(path, color);
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

fn dashed_round_rectangle(bounds: Bounds<Pixels>, radius: Pixels) -> Option<gpui::Path> {
    let (left, right) = (bounds.left(), bounds.right());
    let (top, bottom) = (bounds.top(), bounds.bottom());
    let sides = [
        (point(right - radius, top), point(right, top + radius)),
        (point(right, bottom - radius), point(right - radius, bottom)),
        (point(left + radius, bottom), point(left, bottom - radius)),
        (point(left, top + radius), point(left + radius, top)),
    ];
    let mut line = PathBuilder::stroke(px(LINE_WIDTH)).dash_array(&[px(DASH_LENGTH); 2]);
    line.move_to(point(left + radius, top));
    for (before_corner, after_corner) in sides {
        line.line_to(before_corner);
        line.arc_to(point(radius, radius), px(0.0), false, true, after_corner);
    }
    line.build().ok()
}
