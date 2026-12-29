//! Braille patterns, U+2800 to U+28FF.

use super::canvas::Canvas;

/// The column and row of the dot each bit of a pattern stands for.
const DOTS: [(usize, usize); 8] = [
    (0, 0),
    (0, 1),
    (0, 2),
    (1, 0),
    (1, 1),
    (1, 2),
    (0, 3),
    (1, 3),
];

/// Where the dots sit along one side of a cell.
struct Spacing {
    margin: i32,
    gap: i32,
    /// Pixels no dot, gap or margin has taken.
    spare: i32,
}

pub(super) fn draw(character: char, canvas: &mut Canvas) {
    let (dot, columns, rows) = places(canvas.metrics.width, canvas.metrics.height);
    let pattern = u32::from(character) - 0x2800;
    for (bit, (column, row)) in DOTS.into_iter().enumerate() {
        if pattern & (1 << bit) != 0 {
            let left = columns.margin + (dot + columns.gap) * column as i32;
            let top = rows.margin + (dot + rows.gap) * row as i32;
            canvas.solid_box(left, top, left + dot, top + dot);
        }
    }
}

/// Ghostty's order for handing out what the even split leaves over: a dot at
/// all, then margins, then gaps, wider margins, and last a bigger dot.
fn places(width: i32, height: i32) -> (i32, Spacing, Spacing) {
    let mut dot = (width / 4).min(height / 8);
    let spread = |length: i32, dots: i32| {
        let gap = length / (dots * 2);
        let margin = gap / 2;
        Spacing {
            margin,
            gap,
            spare: length - 2 * margin - (dots - 1) * gap - dots * dot,
        }
    };
    let mut columns = spread(width, 2);
    let mut rows = spread(height, 4);

    if dot == 0 && columns.spare >= 2 && rows.spare >= 4 {
        dot = 1;
        columns.spare -= 2;
        rows.spare -= 4;
    }
    for side in [&mut columns, &mut rows] {
        if side.margin == 0 && side.spare >= 2 {
            side.margin = 1;
            side.spare -= 2;
        }
    }
    for (side, gaps) in [(&mut columns, 1), (&mut rows, 3)] {
        if side.spare >= gaps {
            side.gap += 1;
            side.spare -= gaps;
        }
    }
    for side in [&mut columns, &mut rows] {
        if side.spare >= 2 {
            side.margin += 1;
            side.spare -= 2;
        }
    }
    if columns.spare >= 2 && rows.spare >= 4 {
        dot += 1;
    }
    (dot, columns, rows)
}
