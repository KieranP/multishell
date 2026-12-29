//! Kitty's branch drawing characters for git graphs, U+F5D0 to U+F60D.

use super::box_drawing::arc;
use super::canvas::{Canvas, Shade};
use super::cell_parts::{Corner, Edge, horizontal_middle_line, middle, vertical_middle_line};
use crate::svg_path::Outline;

/// Which edges each pair of nodes from U+F5EE is joined to, the filled node
/// first.
const NODE_EDGES: [&[Edge]; 16] = [
    &[],
    &[Edge::Right],
    &[Edge::Left],
    &[Edge::Left, Edge::Right],
    &[Edge::Bottom],
    &[Edge::Top],
    &[Edge::Top, Edge::Bottom],
    &[Edge::Right, Edge::Bottom],
    &[Edge::Left, Edge::Bottom],
    &[Edge::Top, Edge::Right],
    &[Edge::Top, Edge::Left],
    &[Edge::Top, Edge::Bottom, Edge::Right],
    &[Edge::Top, Edge::Bottom, Edge::Left],
    &[Edge::Bottom, Edge::Left, Edge::Right],
    &[Edge::Top, Edge::Left, Edge::Right],
    &[Edge::Top, Edge::Bottom, Edge::Left, Edge::Right],
];

type DrawLine = fn(&mut Canvas);

pub(super) fn draw(character: char, canvas: &mut Canvas) {
    use Corner::{BottomLeft, BottomRight, TopLeft, TopRight};

    let code = u32::from(character);
    let (line, corners): (Option<DrawLine>, &[Corner]) = match code {
        0xF5D0 => (Some(horizontal_middle_line), &[]),
        0xF5D1 => (Some(vertical_middle_line), &[]),
        0xF5D2 => return fading_line(canvas, Edge::Right),
        0xF5D3 => return fading_line(canvas, Edge::Left),
        0xF5D4 => return fading_line(canvas, Edge::Bottom),
        0xF5D5 => return fading_line(canvas, Edge::Top),
        0xF5D6 => (None, &[BottomRight]),
        0xF5D7 => (None, &[BottomLeft]),
        0xF5D8 => (None, &[TopRight]),
        0xF5D9 => (None, &[TopLeft]),
        0xF5DA => (Some(vertical_middle_line), &[TopRight]),
        0xF5DB => (Some(vertical_middle_line), &[BottomRight]),
        0xF5DC => (None, &[TopRight, BottomRight]),
        0xF5DD => (Some(vertical_middle_line), &[TopLeft]),
        0xF5DE => (Some(vertical_middle_line), &[BottomLeft]),
        0xF5DF => (None, &[TopLeft, BottomLeft]),
        0xF5E0 => (Some(horizontal_middle_line), &[BottomLeft]),
        0xF5E1 => (Some(horizontal_middle_line), &[BottomRight]),
        0xF5E2 => (None, &[BottomRight, BottomLeft]),
        0xF5E3 => (Some(horizontal_middle_line), &[TopLeft]),
        0xF5E4 => (Some(horizontal_middle_line), &[TopRight]),
        0xF5E5 => (None, &[TopRight, TopLeft]),
        0xF5E6 => (Some(vertical_middle_line), &[TopLeft, TopRight]),
        0xF5E7 => (Some(vertical_middle_line), &[BottomLeft, BottomRight]),
        0xF5E8 => (Some(horizontal_middle_line), &[BottomLeft, TopLeft]),
        0xF5E9 => (Some(horizontal_middle_line), &[TopRight, BottomRight]),
        0xF5EA => (Some(vertical_middle_line), &[TopLeft, BottomRight]),
        0xF5EB => (Some(vertical_middle_line), &[TopRight, BottomLeft]),
        0xF5EC => (Some(horizontal_middle_line), &[TopLeft, BottomRight]),
        0xF5ED => (Some(horizontal_middle_line), &[TopRight, BottomLeft]),
        0xF5EE..=0xF60D => {
            let node = code - 0xF5EE;
            let Some(edges) = NODE_EDGES.get((node / 2) as usize) else {
                return;
            };
            return branch_node(canvas, edges, node.is_multiple_of(2));
        }
        _ => return,
    };
    if let Some(line) = line {
        line(canvas);
    }
    for corner in corners {
        arc(canvas, *corner);
    }
}

fn branch_node(canvas: &mut Canvas, edges: &[Edge], is_filled: bool) {
    let (width, height) = (canvas.metrics.width, canvas.metrics.height);
    let light = canvas.metrics.box_thickness;
    let half_line = f64::from(light) / 2.0;
    let top = middle(height, light);
    let left = middle(width, light);
    let center_x = f64::from(left) + half_line;
    let center_y = f64::from(top) + half_line;
    let radius = center_x
        .min(center_y)
        .min(canvas.width() - center_x)
        .min(canvas.height() - center_y);
    for edge in edges {
        match edge {
            Edge::Top => {
                let end = (center_y - radius + half_line).ceil() as i32;
                canvas.solid_box(left, 0, left + light, end);
            }
            Edge::Right => {
                let start = (center_x + radius - half_line).floor() as i32;
                canvas.solid_box(start, top, width, top + light);
            }
            Edge::Bottom => {
                let start = (center_y + radius - half_line).floor() as i32;
                canvas.solid_box(left, start, left + light, height);
            }
            Edge::Left => {
                let end = (center_x - radius + half_line).ceil() as i32;
                canvas.solid_box(0, top, end, top + light);
            }
        }
    }
    if is_filled {
        canvas.fill(Outline::circle(center_x, center_y, radius));
    } else {
        let ring = Outline::circle(center_x, center_y, radius - half_line);
        canvas.stroke(ring, f64::from(light));
    }
}

/// A line through the cell that fades to nothing as it nears `edge`.
fn fading_line(canvas: &mut Canvas, edge: Edge) {
    let (width, height) = (canvas.metrics.width, canvas.metrics.height);
    let light = canvas.metrics.box_thickness;
    let is_vertical = matches!(edge, Edge::Top | Edge::Bottom);
    let length = if is_vertical { height } else { width };
    for at in 0..length {
        let along = f64::from(at) / f64::from(length);
        let strength = match edge {
            Edge::Top | Edge::Left => along,
            Edge::Bottom | Edge::Right => 1.0 - along,
        };
        let shade = Shade((255.0 * strength).round() as u8);
        if is_vertical {
            let left = middle(width, light);
            canvas.shaded_box(left, at, left + light, at + 1, shade);
        } else {
            let top = middle(height, light);
            canvas.shaded_box(at, top, at + 1, top + light, shade);
        }
    }
}
