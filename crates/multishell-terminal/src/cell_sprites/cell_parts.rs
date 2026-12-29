//! Fractions of a cell, the lines through its middle and the bend of a round
//! corner, which the character sets share.

use std::f64::consts::SQRT_2;

use super::canvas::{Canvas, Shade};

pub(super) const WHOLE: (f64, f64) = (0.0, 1.0);
pub(super) const FIRST_HALF: (f64, f64) = (0.0, 0.5);
pub(super) const SECOND_HALF: (f64, f64) = (0.5, 1.0);

/// How far along its tangent a curve's control point sits for a quarter circle.
pub(super) const QUARTER_CIRCLE: f64 = (SQRT_2 - 1.0) * 4.0 / 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    Start,
    Middle,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Edge {
    Top,
    Right,
    Bottom,
    Left,
}

/// The pixel a block starting at `fraction` starts at. Measured from the far
/// end, so both halves of an odd length come out the same size.
fn first_pixel(fraction: f64, length: i32) -> i32 {
    let length = f64::from(length);
    (length - ((1.0 - fraction) * length).round()) as i32
}

fn end_pixel(fraction: f64, length: i32) -> i32 {
    (fraction * f64::from(length)).round() as i32
}

/// Fills from one fraction of the cell to another, across and down.
pub(super) fn fill(canvas: &mut Canvas, across: (f64, f64), down: (f64, f64)) {
    let (width, height) = (canvas.metrics.width, canvas.metrics.height);
    canvas.solid_box(
        first_pixel(across.0, width),
        first_pixel(down.0, height),
        end_pixel(across.1, width),
        end_pixel(down.1, height),
    );
}

/// A block of a fraction of the cell's width and height, against an edge or
/// in the middle.
pub(super) fn block(canvas: &mut Canvas, place: (Place, Place), size: (f64, f64), shade: Shade) {
    let (width, height) = (canvas.metrics.width, canvas.metrics.height);
    let start = |place: Place, length: i32, part: i32| match place {
        Place::Start => 0,
        Place::Middle => (length - part) / 2,
        Place::End => length - part,
    };
    let (across, down) = (end_pixel(size.0, width), end_pixel(size.1, height));
    let (left, top) = (start(place.0, width, across), start(place.1, height, down));
    canvas.shaded_box(left, top, left + across, top + down, shade);
}

/// Where a line `thickness` across starts, to run through the middle of
/// `length`.
pub(super) fn middle(length: i32, thickness: i32) -> i32 {
    (length - thickness).max(0) / 2
}

pub(super) fn horizontal_middle_line(canvas: &mut Canvas) {
    let thickness = canvas.metrics.box_thickness;
    let top = middle(canvas.metrics.height, thickness);
    canvas.solid_box(0, top, canvas.metrics.width, top + thickness);
}

pub(super) fn vertical_middle_line(canvas: &mut Canvas) {
    let thickness = canvas.metrics.box_thickness;
    let left = middle(canvas.metrics.width, thickness);
    canvas.solid_box(left, 0, left + thickness, canvas.metrics.height);
}

/// Where an outline starts or ends, at an edge or the middle each way.
pub(super) fn point(canvas: &Canvas, place: (Place, Place)) -> (f64, f64) {
    let along = |place: Place, length: f64| match place {
        Place::Start => 0.0,
        Place::Middle => length / 2.0,
        Place::End => length,
    };
    (
        along(place.0, canvas.width()),
        along(place.1, canvas.height()),
    )
}
