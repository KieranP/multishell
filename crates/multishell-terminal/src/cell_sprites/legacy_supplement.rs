//! Symbols for Legacy Computing Supplement, among U+1CC1B to U+1CEAF.

use super::box_drawing::{Lines, draw_lines};
use super::canvas::Canvas;
use super::cell_parts::{Corner, Place, QUARTER_CIRCLE, fill};
use super::legacy_computing::ring;
use crate::svg_path::Outline;

/// The octants from U+1CD00, a bit for each eighth of the cell, left to right
/// and then down.
const OCTANTS: [u8; 230] = [
    0x04, 0x06, 0x07, 0x08, 0x09, 0x0b, 0x0c, 0x0d, 0x0e, 0x10, 0x11, 0x12, 0x13, 0x15, 0x16, 0x17,
    0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27,
    0x29, 0x2a, 0x2b, 0x2c, 0x2d, 0x2e, 0x2f, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38,
    0x39, 0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a,
    0x4b, 0x4c, 0x4d, 0x4e, 0x4f, 0x51, 0x52, 0x53, 0x54, 0x56, 0x57, 0x58, 0x59, 0x5b, 0x5c, 0x5d,
    0x5e, 0x60, 0x61, 0x62, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x6b, 0x6c, 0x6d, 0x6e,
    0x6f, 0x70, 0x71, 0x72, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x7b, 0x7c, 0x7d, 0x7e,
    0x7f, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x8b, 0x8c, 0x8d, 0x8e, 0x8f,
    0x90, 0x91, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0x9b, 0x9c, 0x9d, 0x9e, 0x9f,
    0xa1, 0xa2, 0xa3, 0xa4, 0xa6, 0xa7, 0xa8, 0xa9, 0xab, 0xac, 0xad, 0xae, 0xb0, 0xb1, 0xb2, 0xb3,
    0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xbb, 0xbc, 0xbd, 0xbe, 0xbf, 0xc1, 0xc2, 0xc3, 0xc4,
    0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xcb, 0xcc, 0xcd, 0xce, 0xcf, 0xd0, 0xd1, 0xd2, 0xd3, 0xd4,
    0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xdb, 0xdc, 0xdd, 0xde, 0xdf, 0xe0, 0xe1, 0xe2, 0xe3, 0xe4,
    0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xeb, 0xec, 0xed, 0xee, 0xef, 0xf1, 0xf2, 0xf3, 0xf4, 0xf6,
    0xf7, 0xf8, 0xf9, 0xfb, 0xfd, 0xfe,
];

/// The quarters of the cell's width, then of its height, the bars from U+1CEA0
/// run from and to.
const QUARTER_BARS: [[i32; 4]; 16] = [
    [2, 4, 3, 4],
    [1, 4, 3, 4],
    [0, 3, 3, 4],
    [0, 2, 3, 4],
    [0, 1, 2, 4],
    [0, 1, 1, 4],
    [0, 1, 0, 3],
    [0, 1, 0, 2],
    [0, 2, 0, 1],
    [0, 3, 0, 1],
    [1, 4, 0, 1],
    [2, 4, 0, 1],
    [3, 4, 0, 2],
    [3, 4, 0, 3],
    [3, 4, 1, 4],
    [3, 4, 2, 4],
];

pub(super) fn draw(character: char, canvas: &mut Canvas) {
    let code = u32::from(character);
    let (width, height) = (canvas.metrics.width, canvas.metrics.height);
    let light = canvas.metrics.box_thickness;
    let (middle_x, middle_y) = (width / 2, height / 2);
    match code {
        0x1CC1B => {
            draw_lines(canvas, Lines::LIGHT_HORIZONTAL);
            canvas.solid_box(width - light, 0, width, middle_y);
        }
        0x1CC1C => {
            draw_lines(canvas, Lines::LIGHT_HORIZONTAL);
            canvas.solid_box(width - light, middle_y, width, height);
        }
        0x1CC1D => {
            canvas.solid_box(0, 0, width, light);
            canvas.solid_box(0, 0, light, middle_y);
        }
        0x1CC1E => {
            canvas.solid_box(0, height - light, width, height);
            canvas.solid_box(0, middle_y, light, height);
        }
        0x1CC21..=0x1CC2F => separated_blocks(canvas, code - 0x1CC20, 2),
        0x1CC30..=0x1CC3F => circle_of_sixteen(canvas, code - 0x1CC30),
        0x1CD00..=0x1CDE5 => {
            if let Some(pattern) = OCTANTS.get((code - 0x1CD00) as usize) {
                octants(canvas, *pattern);
            }
        }
        0x1CE00 => {
            ring(canvas, (Place::Start, Place::Middle));
            ring(canvas, (Place::End, Place::Middle));
        }
        0x1CE01 => {
            ring(canvas, (Place::Middle, Place::Start));
            ring(canvas, (Place::Middle, Place::End));
        }
        0x1CE0B => {
            circle_piece(canvas, (0.0, 0.0), (1.0, 0.5), Corner::TopLeft);
            circle_piece(canvas, (0.0, 0.0), (1.0, 0.5), Corner::BottomLeft);
        }
        0x1CE0C => {
            circle_piece(canvas, (1.0, 0.0), (1.0, 0.5), Corner::TopRight);
            circle_piece(canvas, (1.0, 0.0), (1.0, 0.5), Corner::BottomRight);
        }
        0x1CE16 => {
            draw_lines(canvas, Lines::LIGHT_VERTICAL);
            canvas.solid_box(middle_x, 0, width, light);
        }
        0x1CE17 => {
            draw_lines(canvas, Lines::LIGHT_VERTICAL);
            canvas.solid_box(middle_x, height - light, width, height);
        }
        0x1CE18 => {
            draw_lines(canvas, Lines::LIGHT_VERTICAL);
            canvas.solid_box(0, 0, middle_x, light);
        }
        0x1CE19 => {
            draw_lines(canvas, Lines::LIGHT_VERTICAL);
            canvas.solid_box(0, height - light, middle_x, height);
        }
        0x1CE51..=0x1CE8F => separated_blocks(canvas, code - 0x1CE50, 3),
        0x1CE90..=0x1CE9F => {
            let (column, row) = ((code % 4) as i32, (code - 0x1CE90) as i32 / 4);
            fill_quarters(canvas, [column, column + 1, row, row + 1]);
        }
        0x1CEA0..=0x1CEAF => {
            if let Some(bar) = QUARTER_BARS.get((code - 0x1CEA0) as usize) {
                fill_quarters(canvas, *bar);
            }
        }
        _ => {}
    }
}

fn fill_quarters(canvas: &mut Canvas, [left, right, top, bottom]: [i32; 4]) {
    let quarters = |from: i32, to: i32| (f64::from(from) / 4.0, f64::from(to) / 4.0);
    fill(canvas, quarters(left, right), quarters(top, bottom));
}

fn octants(canvas: &mut Canvas, pattern: u8) {
    for bit in 0..8 {
        if pattern & (1 << bit) != 0 {
            let (left, top) = (bit % 2 * 2, bit / 2);
            fill_quarters(canvas, [left, left + 2, top, top + 1]);
        }
    }
}

/// Two columns of `rows` blocks with space around each, one for every bit of
/// `pattern`. Odd pixels go between the columns and to the middle row.
fn separated_blocks(canvas: &mut Canvas, pattern: u32, rows: i32) {
    let (width, height) = (canvas.metrics.width, canvas.metrics.height);
    let gap = (width / 12).max(1);
    let column_gap = gap * 2 + width % 2;
    let block_width = (width - gap * 2 - column_gap) / 2;
    let spare_height = height % rows;
    let row_gap = gap * 2
        + if rows == 2 {
            spare_height
        } else {
            spare_height / 2
        };
    let block_heights = height - gap * 2 - row_gap * (rows - 1);
    let outer_height = block_heights / rows;
    let middle_height = block_heights - outer_height * (rows - 1);
    let mut top = gap;
    for row in 0..rows {
        let is_middle = rows == 3 && row == 1;
        let block_height = if is_middle {
            middle_height
        } else {
            outer_height
        };
        for column in 0..2 {
            if pattern & (1 << (row * 2 + column)) != 0 {
                let left = gap + (block_width + column_gap) * column;
                canvas.solid_box(left, top, left + block_width, top + block_height);
            }
        }
        top += block_height + row_gap;
    }
}

/// A 4 by 4 block of cells holding one large circle, and in its middle four a
/// small one.
fn circle_of_sixteen(canvas: &mut Canvas, index: u32) {
    let (column, row) = (index % 4, index / 4);
    let corner = match (column < 2, row < 2) {
        (true, true) => Corner::TopLeft,
        (false, true) => Corner::TopRight,
        (true, false) => Corner::BottomLeft,
        (false, false) => Corner::BottomRight,
    };
    let is_inner = |at: u32| at == 1 || at == 2;
    if is_inner(column) && is_inner(row) {
        let cell = (f64::from(column - 1), f64::from(row - 1));
        circle_piece(canvas, cell, (1.0, 1.0), corner);
    } else {
        circle_piece(
            canvas,
            (f64::from(column), f64::from(row)),
            (2.0, 2.0),
            corner,
        );
    }
}

/// The part of an ellipse's quarter that crosses this cell. `cell` is this
/// one's place in the ellipse and `radius` the ellipse's, both in cells.
fn circle_piece(canvas: &mut Canvas, cell: (f64, f64), radius: (f64, f64), corner: Corner) {
    canvas.clip_to_cell();
    let (x, y) = (cell.0 * canvas.width(), cell.1 * canvas.height());
    let (across, down) = (radius.0 * canvas.width(), radius.1 * canvas.height());
    let (bend_x, bend_y) = (across * QUARTER_CIRCLE, down * QUARTER_CIRCLE);
    let thickness = f64::from(canvas.metrics.box_thickness);
    let inset = thickness / 2.0;
    let (left, right) = (inset - x, across * 2.0 - inset - x);
    let (top, bottom) = (inset - y, down * 2.0 - inset - y);
    let (center_x, center_y) = (across - x, down - y);
    let line = match corner {
        Corner::TopLeft => Outline::from(center_x, top).curve_to(
            [(center_x - bend_x, top), (left, center_y - bend_y)],
            (left, center_y),
        ),
        Corner::TopRight => Outline::from(center_x, top).curve_to(
            [(center_x + bend_x, top), (right, center_y - bend_y)],
            (right, center_y),
        ),
        Corner::BottomLeft => Outline::from(left, center_y).curve_to(
            [(left, center_y + bend_y), (center_x - bend_x, bottom)],
            (center_x, bottom),
        ),
        Corner::BottomRight => Outline::from(right, center_y).curve_to(
            [(right, center_y + bend_y), (center_x + bend_x, bottom)],
            (center_x, bottom),
        ),
    };
    canvas.stroke(line, thickness);
}
