//! Box drawing, U+2500 to U+257F.

use super::canvas::Canvas;
use super::cell_parts::{Corner, horizontal_middle_line, middle, vertical_middle_line};
use crate::svg_path::Outline;

/// A character's lines from its centre up, right, down and left: none, light,
/// heavy or double.
const LINES: [(char, &str); 109] = [
    ('─', "-l-l"),
    ('━', "-h-h"),
    ('│', "l-l-"),
    ('┃', "h-h-"),
    ('┌', "-ll-"),
    ('┍', "-hl-"),
    ('┎', "-lh-"),
    ('┏', "-hh-"),
    ('┐', "--ll"),
    ('┑', "--lh"),
    ('┒', "--hl"),
    ('┓', "--hh"),
    ('└', "ll--"),
    ('┕', "lh--"),
    ('┖', "hl--"),
    ('┗', "hh--"),
    ('┘', "l--l"),
    ('┙', "l--h"),
    ('┚', "h--l"),
    ('┛', "h--h"),
    ('├', "lll-"),
    ('┝', "lhl-"),
    ('┞', "hll-"),
    ('┟', "llh-"),
    ('┠', "hlh-"),
    ('┡', "hhl-"),
    ('┢', "lhh-"),
    ('┣', "hhh-"),
    ('┤', "l-ll"),
    ('┥', "l-lh"),
    ('┦', "h-ll"),
    ('┧', "l-hl"),
    ('┨', "h-hl"),
    ('┩', "h-lh"),
    ('┪', "l-hh"),
    ('┫', "h-hh"),
    ('┬', "-lll"),
    ('┭', "-llh"),
    ('┮', "-hll"),
    ('┯', "-hlh"),
    ('┰', "-lhl"),
    ('┱', "-lhh"),
    ('┲', "-hhl"),
    ('┳', "-hhh"),
    ('┴', "ll-l"),
    ('┵', "ll-h"),
    ('┶', "lh-l"),
    ('┷', "lh-h"),
    ('┸', "hl-l"),
    ('┹', "hl-h"),
    ('┺', "hh-l"),
    ('┻', "hh-h"),
    ('┼', "llll"),
    ('┽', "lllh"),
    ('┾', "lhll"),
    ('┿', "lhlh"),
    ('╀', "hlll"),
    ('╁', "llhl"),
    ('╂', "hlhl"),
    ('╃', "hllh"),
    ('╄', "hhll"),
    ('╅', "llhh"),
    ('╆', "lhhl"),
    ('╇', "hhlh"),
    ('╈', "lhhh"),
    ('╉', "hlhh"),
    ('╊', "hhhl"),
    ('╋', "hhhh"),
    ('═', "-d-d"),
    ('║', "d-d-"),
    ('╒', "-dl-"),
    ('╓', "-ld-"),
    ('╔', "-dd-"),
    ('╕', "--ld"),
    ('╖', "--dl"),
    ('╗', "--dd"),
    ('╘', "ld--"),
    ('╙', "dl--"),
    ('╚', "dd--"),
    ('╛', "l--d"),
    ('╜', "d--l"),
    ('╝', "d--d"),
    ('╞', "ldl-"),
    ('╟', "dld-"),
    ('╠', "ddd-"),
    ('╡', "l-ld"),
    ('╢', "d-dl"),
    ('╣', "d-dd"),
    ('╤', "-dld"),
    ('╥', "-ldl"),
    ('╦', "-ddd"),
    ('╧', "ld-d"),
    ('╨', "dl-l"),
    ('╩', "dd-d"),
    ('╪', "ldld"),
    ('╫', "dldl"),
    ('╬', "dddd"),
    ('╴', "---l"),
    ('╵', "l---"),
    ('╶', "-l--"),
    ('╷', "--l-"),
    ('╸', "---h"),
    ('╹', "h---"),
    ('╺', "-h--"),
    ('╻', "--h-"),
    ('╼', "-h-l"),
    ('╽', "l-h-"),
    ('╾', "-l-h"),
    ('╿', "h-l-"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Line {
    None,
    Light,
    Heavy,
    Double,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Lines {
    pub(super) up: Line,
    pub(super) right: Line,
    pub(super) down: Line,
    pub(super) left: Line,
}

impl Lines {
    pub(super) const LIGHT_HORIZONTAL: Lines = Lines {
        up: Line::None,
        right: Line::Light,
        down: Line::None,
        left: Line::Light,
    };
    pub(super) const LIGHT_VERTICAL: Lines = Lines {
        up: Line::Light,
        right: Line::None,
        down: Line::Light,
        left: Line::None,
    };

    fn of(character: char) -> Option<Lines> {
        let index = LINES
            .binary_search_by_key(&character, |(drawn, _)| *drawn)
            .ok()?;
        let (_, letters) = LINES.get(index)?;
        let mut lines = letters.chars().map(|line| match line {
            'l' => Line::Light,
            'h' => Line::Heavy,
            'd' => Line::Double,
            _ => Line::None,
        });
        Some(Lines {
            up: lines.next()?,
            right: lines.next()?,
            down: lines.next()?,
            left: lines.next()?,
        })
    }
}

pub(super) fn draw(character: char, canvas: &mut Canvas) {
    if let Some(lines) = Lines::of(character) {
        return draw_lines(canvas, lines);
    }
    let light = canvas.metrics.box_thickness;
    let heavy = light * 2;
    let gap = light.max(4);
    match character {
        '┄' => horizontal_dashes(canvas, 3, light, gap),
        '┅' => horizontal_dashes(canvas, 3, heavy, gap),
        '┆' => vertical_dashes(canvas, 3, light, gap),
        '┇' => vertical_dashes(canvas, 3, heavy, gap),
        '┈' => horizontal_dashes(canvas, 4, light, gap),
        '┉' => horizontal_dashes(canvas, 4, heavy, gap),
        '┊' => vertical_dashes(canvas, 4, light, gap),
        '┋' => vertical_dashes(canvas, 4, heavy, gap),
        '╌' => horizontal_dashes(canvas, 2, light, light),
        '╍' => horizontal_dashes(canvas, 2, heavy, heavy),
        '╎' => vertical_dashes(canvas, 2, light, heavy),
        '╏' => vertical_dashes(canvas, 2, heavy, heavy),
        '╭' => arc(canvas, Corner::BottomRight),
        '╮' => arc(canvas, Corner::BottomLeft),
        '╯' => arc(canvas, Corner::TopLeft),
        '╰' => arc(canvas, Corner::TopRight),
        '╱' => rising_diagonal(canvas),
        '╲' => falling_diagonal(canvas),
        '╳' => diagonal_cross(canvas),
        _ => {}
    }
}

/// Where a light, heavy or double line lies across one side of a cell.
struct Strokes {
    light: (i32, i32),
    heavy: (i32, i32),
    double: (i32, i32),
}

impl Strokes {
    fn across(length: i32, light: i32) -> Strokes {
        let light_start = middle(length, light);
        let light_end = light_start + light;
        let heavy_start = middle(length, light * 2);
        Strokes {
            light: (light_start, light_end),
            heavy: (heavy_start, heavy_start + light * 2),
            double: ((light_start - light).max(0), light_end + light),
        }
    }

    /// Where a line coming from the cell's start ends, and one from its end
    /// starts, given the lines it meets there and the one opposite.
    fn meeting(&self, crossing: (Line, Line), own: Line, opposite: Line) -> (i32, i32) {
        let has = |line: Line| crossing.0 == line || crossing.1 == line;
        if has(Line::Heavy) {
            (self.heavy.1, self.heavy.0)
        } else if crossing.0 != crossing.1 || own == opposite {
            if has(Line::Double) {
                (self.double.1, self.double.0)
            } else {
                (self.light.1, self.light.0)
            }
        } else if crossing == (Line::None, Line::None) {
            (self.light.1, self.light.0)
        } else {
            (self.light.0, self.light.1)
        }
    }
}

pub(super) fn draw_lines(canvas: &mut Canvas, lines: Lines) {
    let (width, height) = (canvas.metrics.width, canvas.metrics.height);
    let light = canvas.metrics.box_thickness;
    let rows = Strokes::across(height, light);
    let columns = Strokes::across(width, light);
    let (up_end, down_start) = rows.meeting((lines.left, lines.right), lines.up, lines.down);
    let (left_end, right_start) = columns.meeting((lines.up, lines.down), lines.left, lines.right);
    let double_or = |line: Line, inner: i32, other: i32| {
        if line == Line::Double { inner } else { other }
    };

    let vertical = |canvas: &mut Canvas, line: Line, top: (i32, i32), bottom: (i32, i32)| match line
    {
        Line::None => {}
        Line::Light => canvas.solid_box(columns.light.0, top.0, columns.light.1, bottom.0),
        Line::Heavy => canvas.solid_box(columns.heavy.0, top.0, columns.heavy.1, bottom.0),
        Line::Double => {
            canvas.solid_box(columns.double.0, top.0, columns.light.0, bottom.0);
            canvas.solid_box(columns.light.1, top.1, columns.double.1, bottom.1);
        }
    };
    let horizontal =
        |canvas: &mut Canvas, line: Line, left: (i32, i32), right: (i32, i32)| match line {
            Line::None => {}
            Line::Light => canvas.solid_box(left.0, rows.light.0, right.0, rows.light.1),
            Line::Heavy => canvas.solid_box(left.0, rows.heavy.0, right.0, rows.heavy.1),
            Line::Double => {
                canvas.solid_box(left.0, rows.double.0, right.0, rows.light.0);
                canvas.solid_box(left.1, rows.light.1, right.1, rows.double.1);
            }
        };

    let up_ends = match lines.up {
        Line::Double => (
            double_or(lines.left, rows.light.0, up_end),
            double_or(lines.right, rows.light.0, up_end),
        ),
        _ => (up_end, up_end),
    };
    vertical(canvas, lines.up, (0, 0), up_ends);
    let right_starts = match lines.right {
        Line::Double => (
            double_or(lines.up, columns.light.1, right_start),
            double_or(lines.down, columns.light.1, right_start),
        ),
        _ => (right_start, right_start),
    };
    horizontal(canvas, lines.right, right_starts, (width, width));
    let down_starts = match lines.down {
        Line::Double => (
            double_or(lines.left, rows.light.1, down_start),
            double_or(lines.right, rows.light.1, down_start),
        ),
        _ => (down_start, down_start),
    };
    vertical(canvas, lines.down, down_starts, (height, height));
    let left_ends = match lines.left {
        Line::Double => (
            double_or(lines.up, columns.light.0, left_end),
            double_or(lines.down, columns.light.0, left_end),
        ),
        _ => (left_end, left_end),
    };
    horizontal(canvas, lines.left, (0, 0), left_ends);
}

/// How far a diagonal runs past the cell's corners to meet the next one's,
/// keeping its slope.
fn overshoot(canvas: &Canvas) -> (f64, f64) {
    let (width, height) = (canvas.width(), canvas.height());
    (
        0.5 * (width / height).min(1.0),
        0.5 * (height / width).min(1.0),
    )
}

pub(super) fn rising_diagonal(canvas: &mut Canvas) {
    let (beside, beyond) = overshoot(canvas);
    let line =
        Outline::from(canvas.width() + beside, -beyond).line_to(-beside, canvas.height() + beyond);
    canvas.stroke(line, f64::from(canvas.metrics.box_thickness));
}

pub(super) fn falling_diagonal(canvas: &mut Canvas) {
    let (beside, beyond) = overshoot(canvas);
    let line =
        Outline::from(-beside, -beyond).line_to(canvas.width() + beside, canvas.height() + beyond);
    canvas.stroke(line, f64::from(canvas.metrics.box_thickness));
}

pub(super) fn diagonal_cross(canvas: &mut Canvas) {
    rising_diagonal(canvas);
    falling_diagonal(canvas);
}

/// A rounded corner joining the cell's middle lines at the two edges `corner`
/// touches.
pub(super) fn arc(canvas: &mut Canvas, corner: Corner) {
    let (width, height) = (canvas.width(), canvas.height());
    let light = canvas.metrics.box_thickness;
    let thickness = f64::from(light);
    let center_x = f64::from(middle(canvas.metrics.width, light)) + thickness / 2.0;
    let center_y = f64::from(middle(canvas.metrics.height, light)) + thickness / 2.0;
    let radius = width.min(height) / 2.0;
    let bend = 0.25 * radius;
    let (edge_y, down) = match corner {
        Corner::TopLeft | Corner::TopRight => (0.0, -1.0),
        Corner::BottomLeft | Corner::BottomRight => (height, 1.0),
    };
    let (edge_x, right) = match corner {
        Corner::TopLeft | Corner::BottomLeft => (0.0, -1.0),
        Corner::TopRight | Corner::BottomRight => (width, 1.0),
    };
    let line = Outline::from(center_x, edge_y)
        .line_to(center_x, center_y + down * radius)
        .curve_to(
            [
                (center_x, center_y + down * bend),
                (center_x + right * bend, center_y),
            ],
            (center_x + right * radius, center_y),
        )
        .line_to(edge_x, center_y);
    canvas.stroke(line, thickness);
}

/// Each dash's start and end along `length`, with as many gaps as dashes.
/// Spare pixels go to the dashes, where they show less than in the gaps.
fn dashes(length: i32, count: i32, wanted_gap: i32, start: impl Fn(i32) -> i32) -> Vec<(i32, i32)> {
    let gap = wanted_gap.min(length / (2 * count));
    let drawn = length - count * gap;
    let mut at = start(gap);
    (0..count)
        .map(|index| {
            let from = at;
            let to = from + drawn / count + i32::from(index < drawn % count);
            at = to + gap;
            (from, to)
        })
        .collect()
}

/// Half a gap at each end, so dashes run evenly from cell to cell.
fn horizontal_dashes(canvas: &mut Canvas, count: i32, thickness: i32, gap: i32) {
    if canvas.metrics.width < count * 2 {
        return horizontal_middle_line(canvas);
    }
    let top = middle(canvas.metrics.height, thickness);
    for (from, to) in dashes(canvas.metrics.width, count, gap, |gap| gap / 2) {
        canvas.solid_box(from, top, to, top + thickness);
    }
}

/// The whole gap at the bottom, so a solid line above is met with none.
fn vertical_dashes(canvas: &mut Canvas, count: i32, thickness: i32, gap: i32) {
    if canvas.metrics.height < count * 2 {
        return vertical_middle_line(canvas);
    }
    let left = middle(canvas.metrics.width, thickness);
    for (from, to) in dashes(canvas.metrics.height, count, gap, |_| 0) {
        canvas.solid_box(left, from, left + thickness, to);
    }
}
