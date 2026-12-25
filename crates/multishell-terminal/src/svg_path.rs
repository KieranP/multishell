//! Shapes written as SVG, which is how GPUI takes one to draw as a mask.

use std::fmt::{Display, Write};

use skrifa::outline::pen::OutlinePen;

use super::cell_sprites::PixelBox;

/// `shapes` seen through `area`, a unit of theirs being a pixel of it.
pub(crate) fn svg_document(area: PixelBox, shapes: &str) -> String {
    let (x, y) = (area.left, area.top);
    let (width, height) = (area.right - x, area.bottom - y);
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="{x} {y} {width} {height}" stroke-miterlimit="10">{shapes}</svg>"#
    )
}

/// A line through points and curves, in SVG's path notation.
#[derive(Clone, Debug, Default)]
pub(crate) struct Outline(String);

impl Outline {
    pub(crate) fn from(x: f64, y: f64) -> Outline {
        Outline::default().then('M', &[x, y])
    }

    pub(crate) fn line_to(self, x: f64, y: f64) -> Outline {
        self.then('L', &[x, y])
    }

    pub(crate) fn curve_to(self, controls: [(f64, f64); 2], end: (f64, f64)) -> Outline {
        let [first, second] = controls;
        self.then('C', &[first.0, first.1, second.0, second.1, end.0, end.1])
    }

    pub(crate) fn closed(self) -> Outline {
        self.then('Z', &[])
    }

    pub(crate) fn polygon(points: &[(f64, f64)]) -> Outline {
        let mut outline = Outline::default();
        for (index, (x, y)) in points.iter().enumerate() {
            outline = outline.then(if index == 0 { 'M' } else { 'L' }, &[*x, *y]);
        }
        outline.closed()
    }

    pub(crate) fn circle(x: f64, y: f64, radius: f64) -> Outline {
        let half_way = |dy: f64| [radius, radius, 0.0, 1.0, 0.0, 0.0, dy];
        Outline::from(x, y - radius)
            .then('a', &half_way(2.0 * radius))
            .then('a', &half_way(-2.0 * radius))
            .closed()
    }

    pub(crate) fn data(&self) -> &str {
        &self.0
    }

    fn then(mut self, command: char, numbers: &[f64]) -> Outline {
        self.push(command, numbers);
        self
    }

    fn push(&mut self, command: char, numbers: &[impl Display]) {
        self.0.push(command);
        for number in numbers {
            let _into_a_string = write!(self.0, "{number} ");
        }
    }
}

impl OutlinePen for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.push('M', &[x, y]);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.push('L', &[x, y]);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.push('Q', &[x1, y1, x, y]);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.push('C', &[x1, y1, x2, y2, x, y]);
    }

    fn close(&mut self) {
        self.push('Z', &[0.0; 0]);
    }
}
