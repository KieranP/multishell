//! The geometric Powerline separators, among U+E0B0 to U+E0D4.

use std::f64::consts::SQRT_2;

use super::box_drawing::{falling_diagonal, rising_diagonal};
use super::canvas::Canvas;
use crate::svg_path::Outline;

/// How far along its tangent a curve's control point sits for a quarter circle.
pub(super) const QUARTER_CIRCLE: f64 = (SQRT_2 - 1.0) * 4.0 / 3.0;

pub(super) fn draw(character: char, canvas: &mut Canvas) {
    let (width, height) = (canvas.width(), canvas.height());
    let top_left = (0.0, 0.0);
    let top_right = (width, 0.0);
    let bottom_left = (0.0, height);
    let bottom_right = (width, height);
    match u32::from(character) {
        0xE0B0 => canvas.fill(Outline::polygon(&[
            top_left,
            (width, height / 2.0),
            bottom_left,
        ])),
        0xE0B1 => arrow_head(canvas),
        0xE0B2 => canvas.fill(Outline::polygon(&[
            top_right,
            (0.0, height / 2.0),
            bottom_right,
        ])),
        0xE0B3 => {
            arrow_head(canvas);
            canvas.mirror();
        }
        0xE0B4 => canvas.fill(half_circle(canvas).closed()),
        0xE0B5 => half_circle_outline(canvas),
        0xE0B6 => {
            canvas.fill(half_circle(canvas).closed());
            canvas.mirror();
        }
        0xE0B7 => {
            half_circle_outline(canvas);
            canvas.mirror();
        }
        0xE0B8 => canvas.fill(Outline::polygon(&[top_left, bottom_right, bottom_left])),
        0xE0B9 | 0xE0BF => falling_diagonal(canvas),
        0xE0BA => canvas.fill(Outline::polygon(&[top_right, bottom_right, bottom_left])),
        0xE0BB | 0xE0BD => rising_diagonal(canvas),
        0xE0BC => canvas.fill(Outline::polygon(&[top_left, top_right, bottom_left])),
        0xE0BE => canvas.fill(Outline::polygon(&[top_left, top_right, bottom_right])),
        0xE0D2 => split_arrow_tail(canvas),
        0xE0D4 => {
            split_arrow_tail(canvas);
            canvas.mirror();
        }
        _ => {}
    }
}

fn arrow_head(canvas: &mut Canvas) {
    let (width, height) = (canvas.width(), canvas.height());
    let line = Outline::from(0.0, 0.0)
        .line_to(width, height / 2.0)
        .line_to(0.0, height);
    canvas.stroke(line, f64::from(canvas.metrics.box_thickness));
}

/// From the cell's top left round to its bottom left.
fn half_circle(canvas: &Canvas) -> Outline {
    let height = canvas.height();
    let radius = canvas.width().min(height / 2.0);
    let bend = radius * QUARTER_CIRCLE;
    Outline::from(0.0, 0.0)
        .curve_to([(bend, 0.0), (radius, radius - bend)], (radius, radius))
        .line_to(radius, height - radius)
        .curve_to(
            [(radius, height - radius + bend), (bend, height)],
            (0.0, height),
        )
}

fn half_circle_outline(canvas: &mut Canvas) {
    let edge = half_circle(canvas);
    let thickness = f64::from(canvas.metrics.box_thickness);
    canvas.inner_stroke(edge.clone(), edge.closed(), thickness);
}

/// The cell less an arrow's tail pointing in from the right and the line it
/// trails.
fn split_arrow_tail(canvas: &mut Canvas) {
    let (width, height) = (canvas.width(), canvas.height());
    let half_line = f64::from(canvas.metrics.box_thickness) / 2.0;
    for (edge, inner) in [
        (0.0, height / 2.0 - half_line),
        (height, height / 2.0 + half_line),
    ] {
        canvas.fill(Outline::polygon(&[
            (0.0, edge),
            (width, edge),
            (width / 2.0, inner),
            (0.0, inner),
        ]));
    }
}
