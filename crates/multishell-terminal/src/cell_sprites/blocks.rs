//! Block elements, U+2580 to U+259F.

use super::canvas::{Canvas, Shade};
use super::cell_parts::{FIRST_HALF, Place, SECOND_HALF, block, fill};

/// The quadrants of U+2596 to U+259F: top left, top right, bottom left and
/// bottom right.
const QUADRANTS: [[bool; 4]; 10] = {
    const O: bool = false;
    const X: bool = true;
    [
        [O, O, X, O],
        [O, O, O, X],
        [X, O, O, O],
        [X, O, X, X],
        [X, O, O, X],
        [X, X, X, O],
        [X, X, O, X],
        [O, X, O, O],
        [O, X, X, O],
        [O, X, X, X],
    ]
};

pub(super) fn draw(character: char, canvas: &mut Canvas) {
    let code = u32::from(character);
    match character {
        '▀' => upper(canvas, 0.5),
        '▁'..='█' => lower(canvas, f64::from(code - 0x2580) / 8.0),
        '▉'..='▏' => left(canvas, f64::from(0x2590 - code) / 8.0),
        '▐' => right(canvas, 0.5),
        '░' => shade_cell(canvas, Shade::LIGHT),
        '▒' => shade_cell(canvas, Shade::MEDIUM),
        '▓' => shade_cell(canvas, Shade::DARK),
        '▔' => upper(canvas, 0.125),
        '▕' => right(canvas, 0.125),
        '▖'..='▟' => {
            if let Some(quadrants) = QUADRANTS.get((code - 0x2596) as usize) {
                draw_quadrants(canvas, *quadrants);
            }
        }
        _ => {}
    }
}

fn draw_quadrants(canvas: &mut Canvas, quadrants: [bool; 4]) {
    let places = [
        (FIRST_HALF, FIRST_HALF),
        (SECOND_HALF, FIRST_HALF),
        (FIRST_HALF, SECOND_HALF),
        (SECOND_HALF, SECOND_HALF),
    ];
    for (across, down) in places
        .into_iter()
        .zip(quadrants)
        .filter_map(|(place, is_filled)| is_filled.then_some(place))
    {
        fill(canvas, across, down);
    }
}

pub(super) fn shade_cell(canvas: &mut Canvas, shade: Shade) {
    let (width, height) = (canvas.metrics.width, canvas.metrics.height);
    canvas.shaded_box(0, 0, width, height, shade);
}

pub(super) fn upper(canvas: &mut Canvas, part: f64) {
    block(
        canvas,
        (Place::Start, Place::Start),
        (1.0, part),
        Shade::SOLID,
    );
}

pub(super) fn lower(canvas: &mut Canvas, part: f64) {
    block(
        canvas,
        (Place::Start, Place::End),
        (1.0, part),
        Shade::SOLID,
    );
}

pub(super) fn left(canvas: &mut Canvas, part: f64) {
    block(
        canvas,
        (Place::Start, Place::Start),
        (part, 1.0),
        Shade::SOLID,
    );
}

pub(super) fn right(canvas: &mut Canvas, part: f64) {
    block(
        canvas,
        (Place::End, Place::Start),
        (part, 1.0),
        Shade::SOLID,
    );
}
