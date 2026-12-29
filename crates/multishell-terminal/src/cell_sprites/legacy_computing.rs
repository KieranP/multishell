//! Symbols for Legacy Computing, U+1FB00 to U+1FBFF.

use super::blocks::{left, lower, right, shade_cell, upper};
use super::box_drawing::{Line, Lines, diagonal_cross, draw_lines};
use super::canvas::{Canvas, Shade};
use super::cell_parts::{Corner, Edge, FIRST_HALF, Place, SECOND_HALF, WHOLE, block, fill, point};
use super::corner_triangles::filled;
use crate::svg_path::Outline;

const THIRDS: [(f64, f64); 3] = [(0.0, 1.0 / 3.0), (1.0 / 3.0, 2.0 / 3.0), (2.0 / 3.0, 1.0)];

/// The wedges from U+1FB3C, each as the parts of a cell 3 wide and 4 tall they
/// cover.
const MOSAICS: [&str; 44] = [
    "... ... #.. ##.",
    "... ... #.. ###",
    "... #.. #.. ##.",
    "... #.. ##. ###",
    "#.. #.. ##. ##.",
    ".## ### ### ###",
    "..# ### ### ###",
    ".## .## ### ###",
    "..# .## ### ###",
    ".## .## .## ###",
    "... ..# ### ###",
    "... ... ..# .##",
    "... ... ..# ###",
    "... ..# ..# .##",
    "... ..# .## ###",
    "..# ..# .## .##",
    "##. ### ### ###",
    "#.. ### ### ###",
    "##. ##. ### ###",
    "#.. ##. ### ###",
    "##. ##. ##. ###",
    "... #.. ### ###",
    "### ### ### .##",
    "### ### ### ..#",
    "### ### .## .##",
    "### ### .## ..#",
    "### .## .## .##",
    "##. #.. ... ...",
    "### #.. ... ...",
    "##. #.. #.. ...",
    "### ##. #.. ...",
    "##. ##. #.. #..",
    "### ### #.. ...",
    "### ### ### ##.",
    "### ### ### #..",
    "### ### ##. ##.",
    "### ### ##. #..",
    "### ##. ##. ##.",
    ".## ..# ... ...",
    "### ..# ... ...",
    ".## ..# ..# ...",
    "### .## ..# ...",
    ".## .## ..# ..#",
    "### ### ..# ...",
];

/// The sides of a diamond each character from U+1FBA0 has, by the corner of the
/// cell each cuts off.
const DIAMOND_CORNERS: [&[Corner]; 15] = {
    use Corner::{BottomLeft, BottomRight, TopLeft, TopRight};
    [
        &[TopLeft],
        &[TopRight],
        &[BottomLeft],
        &[BottomRight],
        &[TopLeft, BottomLeft],
        &[TopRight, BottomRight],
        &[BottomLeft, BottomRight],
        &[TopLeft, TopRight],
        &[TopLeft, BottomRight],
        &[TopRight, BottomLeft],
        &[TopRight, BottomLeft, BottomRight],
        &[TopLeft, BottomLeft, BottomRight],
        &[TopLeft, TopRight, BottomRight],
        &[TopLeft, TopRight, BottomLeft],
        &[TopLeft, TopRight, BottomLeft, BottomRight],
    ]
};

const TOP_LEFT: (Place, Place) = (Place::Start, Place::Start);
const TOP: (Place, Place) = (Place::Middle, Place::Start);
const TOP_RIGHT: (Place, Place) = (Place::End, Place::Start);
const LEFT: (Place, Place) = (Place::Start, Place::Middle);
const CENTER: (Place, Place) = (Place::Middle, Place::Middle);
const RIGHT: (Place, Place) = (Place::End, Place::Middle);
const BOTTOM_LEFT: (Place, Place) = (Place::Start, Place::End);
const BOTTOM: (Place, Place) = (Place::Middle, Place::End);
const BOTTOM_RIGHT: (Place, Place) = (Place::End, Place::End);

/// The places each line from U+1FBD0 runs through.
const CELL_DIAGONALS: [&[(Place, Place)]; 16] = [
    &[RIGHT, BOTTOM_LEFT],
    &[TOP_RIGHT, LEFT],
    &[TOP_LEFT, RIGHT],
    &[LEFT, BOTTOM_RIGHT],
    &[TOP_LEFT, BOTTOM],
    &[TOP, BOTTOM_RIGHT],
    &[TOP_RIGHT, BOTTOM],
    &[TOP, BOTTOM_LEFT],
    &[TOP_LEFT, CENTER, TOP_RIGHT],
    &[TOP_RIGHT, CENTER, BOTTOM_RIGHT],
    &[BOTTOM_LEFT, CENTER, BOTTOM_RIGHT],
    &[TOP_LEFT, CENTER, BOTTOM_LEFT],
    &[TOP_LEFT, BOTTOM, TOP_RIGHT],
    &[TOP_RIGHT, LEFT, BOTTOM_RIGHT],
    &[BOTTOM_LEFT, TOP, BOTTOM_RIGHT],
    &[TOP_LEFT, RIGHT, BOTTOM_LEFT],
];

pub(super) fn draw(character: char, canvas: &mut Canvas) {
    let code = u32::from(character);
    let half = |canvas: &mut Canvas, place: (Place, Place), size: (f64, f64)| {
        block(canvas, place, size, Shade::MEDIUM);
    };
    match code {
        0x1FB00..=0x1FB3B => sextants(canvas, code - 0x1FB00),
        0x1FB3C..=0x1FB67 => {
            if let Some(pattern) = MOSAICS.get((code - 0x1FB3C) as usize) {
                mosaic(canvas, pattern);
            }
        }
        0x1FB68..=0x1FB6F => {
            let edge = match code % 4 {
                0 => Edge::Left,
                1 => Edge::Top,
                2 => Edge::Right,
                _ => Edge::Bottom,
            };
            edge_triangle(canvas, edge);
            if code < 0x1FB6C {
                canvas.invert();
            }
        }
        0x1FB70..=0x1FB75 => fill(canvas, eighth(code - 0x1FB70 + 1), WHOLE),
        0x1FB76..=0x1FB7B => fill(canvas, WHOLE, eighth(code - 0x1FB76 + 1)),
        0x1FB7C => {
            left(canvas, 0.125);
            lower(canvas, 0.125);
        }
        0x1FB7D => {
            left(canvas, 0.125);
            upper(canvas, 0.125);
        }
        0x1FB7E => {
            right(canvas, 0.125);
            upper(canvas, 0.125);
        }
        0x1FB7F => {
            right(canvas, 0.125);
            lower(canvas, 0.125);
        }
        0x1FB80 => {
            upper(canvas, 0.125);
            lower(canvas, 0.125);
        }
        0x1FB81 => {
            for index in [0, 2, 4, 7] {
                fill(canvas, WHOLE, eighth(index));
            }
        }
        0x1FB82 => upper(canvas, 0.25),
        0x1FB83 => upper(canvas, 0.375),
        0x1FB84 => upper(canvas, 0.625),
        0x1FB85 => upper(canvas, 0.75),
        0x1FB86 => upper(canvas, 0.875),
        0x1FB87 => right(canvas, 0.25),
        0x1FB88 => right(canvas, 0.375),
        0x1FB89 => right(canvas, 0.625),
        0x1FB8A => right(canvas, 0.75),
        0x1FB8B => right(canvas, 0.875),
        0x1FB8C => half(canvas, TOP_LEFT, (0.5, 1.0)),
        0x1FB8D => half(canvas, TOP_RIGHT, (0.5, 1.0)),
        0x1FB8E => half(canvas, TOP_LEFT, (1.0, 0.5)),
        0x1FB8F => half(canvas, BOTTOM_LEFT, (1.0, 0.5)),
        0x1FB90 => shade_cell(canvas, Shade::MEDIUM),
        0x1FB91 => {
            shade_cell(canvas, Shade::MEDIUM);
            upper(canvas, 0.5);
        }
        0x1FB92 => {
            shade_cell(canvas, Shade::MEDIUM);
            lower(canvas, 0.5);
        }
        0x1FB94 => {
            shade_cell(canvas, Shade::MEDIUM);
            right(canvas, 0.5);
        }
        0x1FB95 => checkerboard(canvas, 0),
        0x1FB96 => checkerboard(canvas, 1),
        0x1FB97 => {
            let (width, height) = (canvas.metrics.width, canvas.metrics.height);
            canvas.solid_box(0, height / 4, width, 2 * height / 4);
            canvas.solid_box(0, 3 * height / 4, width, height);
        }
        0x1FB98 => hatching(canvas, |near, far| (near, far)),
        0x1FB99 => hatching(canvas, |near, far| (far, near)),
        0x1FB9A => {
            edge_triangle(canvas, Edge::Top);
            edge_triangle(canvas, Edge::Bottom);
        }
        0x1FB9B => {
            edge_triangle(canvas, Edge::Left);
            edge_triangle(canvas, Edge::Right);
        }
        0x1FB9C => filled(canvas, Corner::TopLeft, Shade::MEDIUM),
        0x1FB9D => filled(canvas, Corner::TopRight, Shade::MEDIUM),
        0x1FB9E => filled(canvas, Corner::BottomRight, Shade::MEDIUM),
        0x1FB9F => filled(canvas, Corner::BottomLeft, Shade::MEDIUM),
        0x1FBA0..=0x1FBAE => {
            if let Some(corners) = DIAMOND_CORNERS.get((code - 0x1FBA0) as usize) {
                diamond(canvas, corners);
            }
        }
        0x1FBAF => draw_lines(
            canvas,
            Lines {
                up: Line::Heavy,
                right: Line::Light,
                down: Line::Heavy,
                left: Line::Light,
            },
        ),
        0x1FBBD => {
            diagonal_cross(canvas);
            canvas.invert();
        }
        0x1FBBE => {
            diamond(canvas, &[Corner::BottomRight]);
            canvas.invert();
        }
        0x1FBBF => {
            diamond(canvas, DIAMOND_CORNERS[14]);
            canvas.invert();
        }
        0x1FBCE => left(canvas, 2.0 / 3.0),
        0x1FBCF => left(canvas, 1.0 / 3.0),
        0x1FBD0..=0x1FBDF => {
            if let Some(places) = CELL_DIAGONALS.get((code - 0x1FBD0) as usize) {
                cell_diagonals(canvas, places);
            }
        }
        0x1FBE0 => ring(canvas, TOP),
        0x1FBE1 => ring(canvas, RIGHT),
        0x1FBE2 => ring(canvas, BOTTOM),
        0x1FBE3 => ring(canvas, LEFT),
        0x1FBE4 => block(canvas, TOP, (0.5, 0.5), Shade::SOLID),
        0x1FBE5 => block(canvas, BOTTOM, (0.5, 0.5), Shade::SOLID),
        0x1FBE6 => block(canvas, LEFT, (0.5, 0.5), Shade::SOLID),
        0x1FBE7 => block(canvas, RIGHT, (0.5, 0.5), Shade::SOLID),
        0x1FBE8 => disc(canvas, TOP),
        0x1FBE9 => disc(canvas, RIGHT),
        0x1FBEA => disc(canvas, BOTTOM),
        0x1FBEB => disc(canvas, LEFT),
        0x1FBEC => disc(canvas, TOP_RIGHT),
        0x1FBED => disc(canvas, BOTTOM_LEFT),
        0x1FBEE => disc(canvas, BOTTOM_RIGHT),
        0x1FBEF => disc(canvas, TOP_LEFT),
        _ => {}
    }
}

fn eighth(index: u32) -> (f64, f64) {
    (f64::from(index) / 8.0, f64::from(index + 1) / 8.0)
}

/// The patterns in order, less the three that are block elements already.
fn sextants(canvas: &mut Canvas, index: u32) {
    let pattern = index + index / 0x14 + 1;
    for (row, down) in THIRDS.into_iter().enumerate() {
        for (column, across) in [FIRST_HALF, SECOND_HALF].into_iter().enumerate() {
            if pattern & (1 << (2 * row + column)) != 0 {
                fill(canvas, across, down);
            }
        }
    }
}

/// Joins the points on the cell's edge where the pattern turns a corner.
fn mosaic(canvas: &mut Canvas, pattern: &str) {
    let rows: Vec<&[u8]> = pattern.split(' ').map(str::as_bytes).collect();
    let is_filled = |row: usize, column: usize| {
        let row = rows.get(row);
        row.and_then(|row| row.get(column)) == Some(&b'#')
    };
    let turns = |row: usize, column: usize| {
        is_filled(row, column) && !(is_filled(row - 1, column) && is_filled(row + 1, column))
    };
    let turns_in_middle =
        |row: usize| is_filled(row, 1) && !(is_filled(row, 0) && is_filled(row, 2));
    let (width, height) = (canvas.width(), canvas.height());
    let (upper, lower) = (height / 3.0, height * (2.0 / 3.0));
    let corners = [
        (is_filled(0, 0), (0.0, 0.0)),
        (turns(1, 0), (0.0, upper)),
        (turns(2, 0), (0.0, lower)),
        (is_filled(3, 0), (0.0, height)),
        (turns_in_middle(3), (width / 2.0, height)),
        (is_filled(3, 2), (width, height)),
        (turns(2, 2), (width, lower)),
        (turns(1, 2), (width, upper)),
        (is_filled(0, 2), (width, 0.0)),
        (turns_in_middle(0), (width / 2.0, 0.0)),
    ];
    let points: Vec<(f64, f64)> = corners
        .into_iter()
        .filter_map(|(is_corner, place)| is_corner.then_some(place))
        .collect();
    canvas.fill(Outline::polygon(&points));
}

/// From one edge of the cell to its centre, on a whole pixel.
fn edge_triangle(canvas: &mut Canvas, edge: Edge) {
    let (width, height) = (canvas.width(), canvas.height());
    let (from, to) = match edge {
        Edge::Top => ((width, 0.0), (0.0, 0.0)),
        Edge::Left => ((0.0, 0.0), (0.0, height)),
        Edge::Bottom => ((0.0, height), (width, height)),
        Edge::Right => ((width, height), (width, 0.0)),
    };
    let center = ((width / 2.0).round(), (height / 2.0).round());
    canvas.fill(Outline::polygon(&[center, from, to]));
}

/// A side of the diamond whose points are the middles of the cell's edges, for
/// each of `corners`.
fn diamond(canvas: &mut Canvas, corners: &[Corner]) {
    let (width, height) = (canvas.width(), canvas.height());
    let center_x = (width / 2.0).ceil();
    let center_y = (height / 2.0).ceil();
    for corner in corners {
        let (from, to) = match corner {
            Corner::TopLeft => ((center_x, 0.0), (0.0, center_y)),
            Corner::TopRight => ((center_x, 0.0), (width, center_y)),
            Corner::BottomLeft => ((center_x, height), (0.0, center_y)),
            Corner::BottomRight => ((center_x, height), (width, center_y)),
        };
        let line = Outline::from(from.0, from.1).line_to(to.0, to.1);
        canvas.stroke(line, f64::from(canvas.metrics.box_thickness));
    }
}

/// Each stretch is a line of its own, as Ghostty draws them, so none is
/// mitred to the next.
fn cell_diagonals(canvas: &mut Canvas, places: &[(Place, Place)]) {
    for (from, to) in places.iter().zip(places.iter().skip(1)) {
        let (from, to) = (point(canvas, *from), point(canvas, *to));
        let line = Outline::from(from.0, from.1).line_to(to.0, to.1);
        canvas.stroke(line, f64::from(canvas.metrics.box_thickness));
    }
}

fn checkerboard(canvas: &mut Canvas, parity: i32) {
    let (width, height) = (canvas.metrics.width, canvas.metrics.height);
    let columns = 4;
    let rows = (4.0 * (canvas.height() / canvas.width())).round() as i32;
    for column in 0..columns {
        for row in 0..rows {
            if (column + row) % 2 == parity {
                canvas.solid_box(
                    width * column / columns,
                    height * row / rows,
                    width * (column + 1) / columns,
                    height * (row + 1) / rows,
                );
            }
        }
    }
}

/// Parallel lines across the cell, `slant` giving each one's ends at the top
/// and the bottom from the nearer and the farther.
fn hatching(canvas: &mut Canvas, slant: impl Fn(f64, f64) -> (f64, f64)) {
    canvas.clip_to_cell();
    let thickness = canvas.metrics.box_thickness;
    let count = canvas.metrics.width / (2 * thickness);
    if count == 0 {
        return;
    }
    let stride = (canvas.width() / f64::from(count)).round();
    for index in -count..=count {
        let near = f64::from(index) * stride;
        let (top, bottom) = slant(near, canvas.width() + near);
        let line = Outline::from(top, 0.0).line_to(bottom, canvas.height());
        canvas.stroke(line, f64::from(thickness));
    }
}

fn circle_radius(canvas: &Canvas) -> f64 {
    0.5 * canvas.width().min(canvas.height())
}

fn disc(canvas: &mut Canvas, place: (Place, Place)) {
    canvas.clip_to_cell();
    let (x, y) = point(canvas, place);
    canvas.fill(Outline::circle(x, y, circle_radius(canvas)));
}

pub(super) fn ring(canvas: &mut Canvas, place: (Place, Place)) {
    canvas.clip_to_cell();
    let thickness = f64::from(canvas.metrics.box_thickness);
    let (x, y) = point(canvas, place);
    let radius = circle_radius(canvas) - thickness / 2.0;
    canvas.stroke(Outline::circle(x, y, radius), thickness);
}
