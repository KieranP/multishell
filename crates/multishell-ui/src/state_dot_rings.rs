//! A state dot's ring and arc as drawings, each in the stroke it is asked for
//! in: only an svg moves on GPUI's own clock, and a small dot's lines are thicker.

use std::f32::consts::TAU;

use gpui::SharedString;

const WHOLE: &str = "state-dot-ring/";
const ARC: &str = "state-dot-arc/";
/// Working's arc, clockwise from the top.
pub(crate) const ARC_SHARE: f32 = 0.2;
/// The side of the square a drawing fills, so a stroke's units are hundredths.
const SIDE: f32 = 100.0;

/// `stroke_share` of the ring's diameter is its line, inside its edge.
pub(crate) fn ring_path(stroke_share: f32) -> SharedString {
    format!("{WHOLE}{stroke_share}").into()
}

pub(crate) fn arc_path(stroke_share: f32) -> SharedString {
    format!("{ARC}{stroke_share}").into()
}

/// `None` for a path that names neither.
pub(crate) fn drawing(path: &str) -> Option<Vec<u8>> {
    let (stroke_share, is_whole) = match path.strip_prefix(WHOLE) {
        Some(share) => (share, true),
        None => (path.strip_prefix(ARC)?, false),
    };
    let stroke = stroke_share.parse::<f32>().ok()? * SIDE;
    let middle = SIDE / 2.0;
    let radius = middle - stroke / 2.0;
    let line = if is_whole {
        format!(r#"<circle cx="{middle}" cy="{middle}" r="{radius}""#)
    } else {
        let (sine, cosine) = (TAU * ARC_SHARE).sin_cos();
        let (top, end_x, end_y) = (
            middle - radius,
            middle + radius * sine,
            middle - radius * cosine,
        );
        format!(r#"<path d="M{middle} {top}A{radius} {radius} 0 0 1 {end_x} {end_y}""#)
    };
    let drawing = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {SIDE} {SIDE}">{line} fill="none" stroke="#000" stroke-width="{stroke}" stroke-linecap="round"/></svg>"##
    );
    Some(drawing.into_bytes())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gpui::{AssetSource, SvgRenderer};

    use super::*;
    use crate::icons::Icons;

    /// The painted pixels of `path` drawn 200 across, by row then column.
    fn painted(path: &str) -> impl Fn(usize, usize) -> bool + use<> {
        let bytes = Icons.load(path).unwrap().unwrap();
        let image = SvgRenderer::new(Arc::new(Icons))
            .render_single_frame(&bytes, 1.0)
            .unwrap();
        assert_eq!(image.size(0).width.0, 200);
        let pixels = image.as_bytes(0).unwrap().to_vec();
        move |row, column| pixels[(row * 200 + column) * 4 + 3] > 127
    }

    #[test]
    fn a_ring_is_drawn_inside_its_edge_in_a_line_of_the_share_asked_for() {
        for share in [0.18, 0.25] {
            let is_painted = painted(&ring_path(share));
            let line = (0..100).filter(|column| is_painted(100, *column)).count();
            assert_eq!(line, (200.0 * share) as usize);
            assert!(is_painted(100, 1) && !is_painted(100, 100));
        }
    }

    #[test]
    fn an_arc_is_the_first_fifth_of_the_ring_clockwise_from_the_top() {
        let is_painted = painted(&arc_path(0.24));
        assert!(is_painted(24, 105) && is_painted(60, 165));
        assert!(!is_painted(100, 176) && !is_painted(24, 60) && !is_painted(100, 24));
    }

    #[test]
    fn a_path_that_names_no_ring_is_no_drawing() {
        assert_eq!(drawing("icons/plus.svg"), None);
        assert_eq!(drawing("state-dot-ring/wide"), None);
    }
}
