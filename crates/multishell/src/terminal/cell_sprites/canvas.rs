//! What a cell's shapes are drawn on, in device pixels from the cell's top
//! left, as Ghostty's sprite canvas is. A shape may run a quarter of a cell over
//! each edge, to meet its neighbour's.

use std::fmt::Write;

use super::SpriteMetrics;

/// More than this and one mask paints in less time than its boxes would.
const MOST_BOXES: usize = 8;

/// How much of the text's colour a pixel takes, as Ghostty's shades are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shade(pub(super) u8);

impl Shade {
    pub(super) const LIGHT: Shade = Shade(0x40);
    pub(super) const MEDIUM: Shade = Shade(0x80);
    pub(super) const DARK: Shade = Shade(0xc0);
    pub(super) const SOLID: Shade = Shade(0xff);

    pub(super) fn opacity(self) -> f32 {
        f32::from(self.0) / 255.0
    }
}

/// Whole device pixels from a cell's top left, the far edges not included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PixelBox {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) right: i32,
    pub(crate) bottom: i32,
}

impl PixelBox {
    fn is_empty(self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    fn overlaps(self, other: PixelBox) -> bool {
        self.left < other.right
            && other.left < self.right
            && self.top < other.bottom
            && other.top < self.bottom
    }

    /// The two as one, where together they are still a box.
    fn joined(self, other: PixelBox) -> Option<PixelBox> {
        let is_one_row = (self.top, self.bottom) == (other.top, other.bottom)
            && self.left <= other.right
            && other.left <= self.right;
        let is_one_column = (self.left, self.right) == (other.left, other.right)
            && self.top <= other.bottom
            && other.top <= self.bottom;
        (is_one_row || is_one_column).then(|| self.hull(other))
    }

    fn hull(self, other: PixelBox) -> PixelBox {
        PixelBox {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

/// How a shape reaches the screen.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Drawing {
    /// Boxes that share no pixel, so a faint colour is nowhere laid on twice.
    Boxes(Vec<(PixelBox, f32)>),
    /// An SVG the size of `area`, tinted by the text's colour.
    Mask { svg: String, area: PixelBox },
}

/// A line through points and curves, in SVG's path notation.
#[derive(Clone, Debug, Default)]
pub(super) struct Outline(String);

impl Outline {
    pub(super) fn from(x: f64, y: f64) -> Outline {
        Outline::default().then('M', &[x, y])
    }

    pub(super) fn line_to(self, x: f64, y: f64) -> Outline {
        self.then('L', &[x, y])
    }

    pub(super) fn curve_to(self, controls: [(f64, f64); 2], end: (f64, f64)) -> Outline {
        let [first, second] = controls;
        self.then('C', &[first.0, first.1, second.0, second.1, end.0, end.1])
    }

    pub(super) fn closed(self) -> Outline {
        self.then('Z', &[])
    }

    pub(super) fn polygon(points: &[(f64, f64)]) -> Outline {
        let mut outline = Outline::default();
        for (index, (x, y)) in points.iter().enumerate() {
            outline = outline.then(if index == 0 { 'M' } else { 'L' }, &[*x, *y]);
        }
        outline.closed()
    }

    pub(super) fn circle(x: f64, y: f64, radius: f64) -> Outline {
        let half_way = |dy: f64| [radius, radius, 0.0, 1.0, 0.0, 0.0, dy];
        Outline::from(x, y - radius)
            .then('a', &half_way(2.0 * radius))
            .then('a', &half_way(-2.0 * radius))
            .closed()
    }

    fn then(mut self, command: char, numbers: &[f64]) -> Outline {
        self.0.push(command);
        for number in numbers {
            let _into_a_string = write!(self.0, "{number} ");
        }
        self
    }
}

#[derive(Clone, Debug)]
enum Shape {
    Box(PixelBox, Shade),
    Fill(Outline, Shade),
    Stroke {
        outline: Outline,
        width: f64,
        has_round_ends: bool,
    },
    /// A line along the inside of a closed outline's edge.
    InnerStroke {
        edge: Outline,
        within: Outline,
        width: f64,
    },
}

pub(super) struct Canvas {
    pub(super) metrics: SpriteMetrics,
    shapes: Vec<Shape>,
    is_inverted: bool,
    is_mirrored: bool,
    is_clipped: bool,
}

impl Canvas {
    pub(super) fn new(metrics: SpriteMetrics) -> Canvas {
        Canvas {
            metrics,
            shapes: Vec::new(),
            is_inverted: false,
            is_mirrored: false,
            is_clipped: false,
        }
    }

    pub(super) fn width(&self) -> f64 {
        f64::from(self.metrics.width)
    }

    pub(super) fn height(&self) -> f64 {
        f64::from(self.metrics.height)
    }

    pub(super) fn overhang_below(&self) -> i32 {
        self.metrics.height / 4
    }

    /// Corners in any order, as Ghostty takes them.
    pub(super) fn shaded_box(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, shade: Shade) {
        let added = PixelBox {
            left: x0.min(x1),
            top: y0.min(y1),
            right: x0.max(x1),
            bottom: y0.max(y1),
        };
        if added.is_empty() {
            return;
        }
        for shape in &mut self.shapes {
            if let Shape::Box(drawn, its_shade) = shape
                && *its_shade == shade
                && let Some(both) = drawn.joined(added)
            {
                *drawn = both;
                return;
            }
        }
        self.shapes.push(Shape::Box(added, shade));
    }

    pub(super) fn solid_box(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        self.shaded_box(x0, y0, x1, y1, Shade::SOLID);
    }

    pub(super) fn fill(&mut self, outline: Outline) {
        self.shaded_fill(outline, Shade::SOLID);
    }

    pub(super) fn shaded_fill(&mut self, outline: Outline, shade: Shade) {
        self.shapes.push(Shape::Fill(outline, shade));
    }

    pub(super) fn stroke(&mut self, outline: Outline, width: f64) {
        self.shapes.push(Shape::Stroke {
            outline,
            width,
            has_round_ends: false,
        });
    }

    pub(super) fn stroke_with_round_ends(&mut self, outline: Outline, width: f64) {
        self.shapes.push(Shape::Stroke {
            outline,
            width,
            has_round_ends: true,
        });
    }

    pub(super) fn inner_stroke(&mut self, edge: Outline, within: Outline, width: f64) {
        self.shapes.push(Shape::InnerStroke {
            edge,
            within,
            width,
        });
    }

    /// Draws what was left blank in the cell in place of what was drawn.
    pub(super) fn invert(&mut self) {
        self.is_inverted = true;
        self.is_clipped = true;
    }

    pub(super) fn mirror(&mut self) {
        self.is_mirrored = true;
    }

    pub(super) fn clip_to_cell(&mut self) {
        self.is_clipped = true;
    }

    pub(super) fn finish(self) -> Drawing {
        if let Some(boxes) = self.boxes_apart() {
            return Drawing::Boxes(boxes);
        }
        let area = self.area();
        Drawing::Mask {
            svg: self.svg(area),
            area,
        }
    }

    fn boxes_apart(&self) -> Option<Vec<(PixelBox, f32)>> {
        if self.is_inverted || self.is_mirrored || self.shapes.len() > MOST_BOXES {
            return None;
        }
        let mut boxes: Vec<(PixelBox, f32)> = Vec::new();
        for shape in &self.shapes {
            let Shape::Box(drawn, shade) = shape else {
                return None;
            };
            if boxes.iter().any(|(other, _)| other.overlaps(*drawn)) {
                return None;
            }
            boxes.push((*drawn, shade.opacity()));
        }
        Some(boxes)
    }

    fn area(&self) -> PixelBox {
        let cell = PixelBox {
            left: 0,
            top: 0,
            right: self.metrics.width,
            bottom: self.metrics.height,
        };
        let is_within_the_cell = self.shapes.iter().all(|shape| match shape {
            Shape::Box(drawn, _) => cell.hull(*drawn) == cell,
            _ => false,
        });
        if self.is_clipped || is_within_the_cell {
            return cell;
        }
        let beside = self.metrics.width / 4;
        let below = self.overhang_below();
        PixelBox {
            left: -beside,
            top: -below,
            right: cell.right + beside,
            bottom: cell.bottom + below,
        }
    }

    fn svg(&self, area: PixelBox) -> String {
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        let (x, y) = (area.left, area.top);
        let everything = format!(r#"x="{x}" y="{y}" width="{width}" height="{height}""#);
        let mut shapes = String::new();
        for (index, shape) in self.shapes.iter().enumerate() {
            shapes.push_str(&shape_svg(shape, index));
        }
        if self.is_mirrored {
            let width = self.metrics.width;
            shapes = format!(r#"<g transform="matrix(-1 0 0 1 {width} 0)">{shapes}</g>"#);
        }
        if self.is_inverted {
            shapes = format!(
                r##"<mask id="blank" maskUnits="userSpaceOnUse" {everything}><rect {everything} fill="#fff"/>{shapes}</mask><rect {everything} mask="url(#blank)"/>"##
            );
        }
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="{x} {y} {width} {height}" stroke-miterlimit="10">{shapes}</svg>"#
        )
    }
}

fn shape_svg(shape: &Shape, index: usize) -> String {
    match shape {
        Shape::Box(drawn, shade) => format!(
            r#"<rect x="{}" y="{}" width="{}" height="{}" fill-opacity="{}"/>"#,
            drawn.left,
            drawn.top,
            drawn.right - drawn.left,
            drawn.bottom - drawn.top,
            shade.opacity(),
        ),
        Shape::Fill(outline, shade) => format!(
            r#"<path d="{}" fill-opacity="{}"/>"#,
            outline.0,
            shade.opacity()
        ),
        Shape::Stroke {
            outline,
            width,
            has_round_ends,
        } => {
            let ends = if *has_round_ends { "round" } else { "butt" };
            format!(
                r##"<path d="{}" fill="none" stroke="#000" stroke-width="{width}" stroke-linecap="{ends}"/>"##,
                outline.0
            )
        }
        Shape::InnerStroke {
            edge,
            within,
            width,
        } => {
            let both_sides = width * 2.0;
            format!(
                r##"<clipPath id="within{index}"><path d="{}"/></clipPath><path d="{}" fill="none" stroke="#000" stroke-width="{both_sides}" clip-path="url(#within{index})"/>"##,
                within.0, edge.0
            )
        }
    }
}
