//! The four half-cell triangles, filled and outlined, among U+25E2 to U+25FF.

use super::canvas::{Canvas, Shade};
use super::cell_parts::Corner;
use crate::svg_path::Outline;

pub(super) fn draw(character: char, canvas: &mut Canvas) {
    match character {
        '◢' => filled(canvas, Corner::BottomRight, Shade::SOLID),
        '◣' => filled(canvas, Corner::BottomLeft, Shade::SOLID),
        '◤' => filled(canvas, Corner::TopLeft, Shade::SOLID),
        '◥' => filled(canvas, Corner::TopRight, Shade::SOLID),
        '◸' => outlined(canvas, Corner::TopLeft),
        '◹' => outlined(canvas, Corner::TopRight),
        '◺' => outlined(canvas, Corner::BottomLeft),
        '◿' => outlined(canvas, Corner::BottomRight),
        _ => {}
    }
}

pub(super) fn filled(canvas: &mut Canvas, corner: Corner, shade: Shade) {
    canvas.shaded_fill(triangle(canvas, corner), shade);
}

fn outlined(canvas: &mut Canvas, corner: Corner) {
    let edge = triangle(canvas, corner);
    let thickness = f64::from(canvas.metrics.box_thickness);
    canvas.inner_stroke(edge.clone(), edge, thickness);
}

/// The half of the cell holding `corner`, cut along the other diagonal.
fn triangle(canvas: &Canvas, corner: Corner) -> Outline {
    let (width, height) = (canvas.width(), canvas.height());
    let top_left = (0.0, 0.0);
    let top_right = (width, 0.0);
    let bottom_left = (0.0, height);
    let bottom_right = (width, height);
    Outline::polygon(&match corner {
        Corner::TopLeft => [top_left, bottom_left, top_right],
        Corner::TopRight => [top_left, bottom_right, top_right],
        Corner::BottomLeft => [top_left, bottom_left, bottom_right],
        Corner::BottomRight => [bottom_left, bottom_right, top_right],
    })
}
