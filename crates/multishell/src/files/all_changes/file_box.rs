//! The box each file of the All changes tab sits in, its border over what it
//! holds as a layer's is. A list item each, so each draws its own part.

use gpui::{
    AnyElement, Bounds, Div, Hsla, Path, PathBuilder, Pixels, canvas, div, point, prelude::*, px,
};

pub(in crate::files) const BOX_MARGIN: f32 = 12.0;
/// Above the first file's box, and between one and the next.
pub(in crate::files) const BOX_GAP: f32 = 10.0;
const BOX_CORNER_RADIUS: f32 = 6.0;
pub(in crate::files) const BOX_BOTTOM_HEIGHT: f32 = BOX_GAP;

/// An item between a file's header and its bottom.
pub(in crate::files) fn boxed(border: Hsla, content: AnyElement) -> Div {
    let sides = over_all().border_l_1().border_r_1().border_color(border);
    div().px(px(BOX_MARGIN)).child(
        div()
            .relative()
            .overflow_hidden()
            .child(content)
            .child(sides),
    )
}

/// Under a header's own content.
pub(in crate::files) fn header_face(border: Hsla, ground: Hsla) -> Div {
    over_all()
        .rounded_t(px(BOX_CORNER_RADIUS))
        .border_1()
        .border_color(border)
        .bg(ground)
}

/// The bottom edge, drawn over the last line the file shows, then the gap to
/// the next file. GPUI clips to no rounded corner, so `behind` covers them.
pub(in crate::files) fn box_bottom(border: Hsla, behind: Hsla) -> Div {
    let edge = div()
        .absolute()
        .top(px(-BOX_CORNER_RADIUS))
        .left(px(BOX_MARGIN))
        .right(px(BOX_MARGIN))
        .h(px(BOX_CORNER_RADIUS))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    for corner in corners_outside(bounds) {
                        window.paint_path(corner, behind);
                    }
                },
            )
            .size_full(),
        )
        .child(
            over_all()
                .rounded_b(px(BOX_CORNER_RADIUS))
                .border_l_1()
                .border_r_1()
                .border_b_1()
                .border_color(border),
        );
    div().relative().h(px(BOX_BOTTOM_HEIGHT)).child(edge)
}

fn over_all() -> Div {
    div().absolute().top_0().left_0().size_full()
}

/// What lies between each bottom corner of `bounds` and its rounding.
fn corners_outside(bounds: Bounds<Pixels>) -> impl Iterator<Item = Path> {
    let radius = px(BOX_CORNER_RADIUS);
    let (top, bottom) = (bounds.bottom() - radius, bounds.bottom());
    let sides = [
        (bounds.left(), bounds.left() + radius),
        (bounds.right(), bounds.right() - radius),
    ];
    sides.into_iter().filter_map(move |(side, inner)| {
        let mut corner = PathBuilder::fill();
        corner.move_to(point(side, top));
        corner.line_to(point(side, bottom));
        corner.line_to(point(inner, bottom));
        let is_clockwise = inner > side;
        corner.arc_to(
            point(radius, radius),
            px(0.0),
            false,
            is_clockwise,
            point(side, top),
        );
        corner.close();
        corner.build().ok()
    })
}
