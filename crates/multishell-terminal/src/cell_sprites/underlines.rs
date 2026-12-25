//! The underlines whose pattern repeats in each cell.

use std::f64::consts::{FRAC_1_SQRT_2, PI};

use super::canvas::Canvas;
use crate::svg_path::Outline;

/// Dots as wide as the line is thick look thin, so they are √2 times that, as
/// many as fit with a dot's width between them and never less than a pixel.
pub(super) fn dotted(canvas: &mut Canvas) {
    let width = canvas.width();
    let thickness = f64::from(canvas.metrics.underline_thickness);
    let radius = FRAC_1_SQRT_2 * thickness;
    let lowest = canvas.height() + f64::from(canvas.overhang_below()) - radius.ceil();
    let y = (f64::from(canvas.metrics.underline_position) + 0.5 * thickness).min(lowest);
    let count = (width / (4.0 * radius))
        .ceil()
        .min((width / (3.0 * radius)).floor())
        .min((width / (2.0 * radius + 1.0)).floor())
        .max(1.0);
    for index in 0..count as i32 {
        let x = (f64::from(index) + 0.5) * width / count;
        canvas.fill(Outline::circle(x, y, radius));
    }
}

pub(super) fn dashed(canvas: &mut Canvas) {
    let (width, height) = (canvas.metrics.width, canvas.metrics.height);
    let thickness = canvas.metrics.underline_thickness;
    let lowest = (height + canvas.overhang_below() - thickness).max(0);
    let y = canvas.metrics.underline_position.min(lowest);
    let dash = width / 3 + 1;
    for x in (0..=width / dash).step_by(2).map(|index| index * dash) {
        canvas.solid_box(x, y, x + dash, y + thickness);
    }
}

/// One wave a cell, its crest in the middle.
pub(super) fn curly(canvas: &mut Canvas) {
    let width = canvas.width();
    let thickness = f64::from(canvas.metrics.underline_thickness);
    let amplitude = width / PI;
    let lowest = canvas.height() + f64::from(canvas.overhang_below()) - amplitude - thickness;
    let top = f64::from(canvas.metrics.underline_position).min(lowest);
    let bottom = top + amplitude;
    let center = width / 2.0;
    let bend = center * 0.4;
    let wave = Outline::from(0.0, bottom)
        .curve_to([(bend, bottom), (center - bend, top)], (center, top))
        .curve_to(
            [(center + bend, top), (width - bend, bottom)],
            (width, bottom),
        );
    canvas.stroke_with_round_ends(wave, thickness);
}
