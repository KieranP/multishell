use std::path::Path;
use std::sync::Arc;

use gpui::{DevicePixels, SvgRenderer, SvgSize, size};

use super::*;

/// Two of the sizes Ghostty keeps reference drawings at: an odd cell with an
/// even line, and an even one with an odd line.
const REFERENCES: [SpriteMetrics; 2] = [reference(11, 21, 2), reference(12, 24, 3)];

/// The two draw a slanted edge's pixels from different samples.
const MOST_ANTIALIASING_DIFFERENCE: u8 = 64;

const fn reference(width: i32, height: i32, thickness: i32) -> SpriteMetrics {
    SpriteMetrics {
        width,
        height,
        box_thickness: thickness,
        underline_position: height - 2 * thickness,
        underline_thickness: thickness,
    }
}

/// How dark each pixel of a cell is, with a quarter cell around it.
struct Pixels {
    width: usize,
    values: Vec<u8>,
}

impl Pixels {
    fn around(metrics: SpriteMetrics) -> Pixels {
        let width = (metrics.width + 2 * (metrics.width / 4)) as usize;
        let height = (metrics.height + 2 * (metrics.height / 4)) as usize;
        Pixels {
            width,
            values: vec![0; width * height],
        }
    }

    fn set(&mut self, metrics: SpriteMetrics, x: i32, y: i32, value: u8) {
        let column = (x + metrics.width / 4) as usize;
        let row = (y + metrics.height / 4) as usize;
        self.values[row * self.width + column] = value;
    }
}

/// As the window paints it: boxes by the pixel, and a mask drawn at twice the
/// size and averaged.
fn painted(renderer: &SvgRenderer, kind: SpriteKind, metrics: SpriteMetrics) -> Pixels {
    let mut pixels = Pixels::around(metrics);
    match draw(kind, metrics).drawing {
        Drawing::Boxes(boxes) => {
            for (drawn, opacity) in boxes {
                for y in drawn.top..drawn.bottom {
                    for x in drawn.left..drawn.right {
                        pixels.set(metrics, x, y, (opacity * 255.0).round() as u8);
                    }
                }
            }
        }
        Drawing::Mask { svg, area } => {
            let parsed = renderer.parse_svg(svg.as_bytes()).unwrap();
            let (width, height) = (area.width(), area.height());
            let doubled = size(DevicePixels(width * 2), DevicePixels(height * 2));
            let image = renderer
                .render_parsed(&parsed, SvgSize::ExactSize(doubled))
                .unwrap();
            let bytes = image.as_bytes(0).unwrap();
            let alpha = |x: i32, y: i32| u32::from(bytes[((y * width * 2 + x) * 4 + 3) as usize]);
            for y in 0..height {
                for x in 0..width {
                    let (left, top) = (x * 2, y * 2);
                    let sum = alpha(left, top)
                        + alpha(left + 1, top)
                        + alpha(left, top + 1)
                        + alpha(left + 1, top + 1);
                    pixels.set(metrics, area.left + x, area.top + y, (sum / 4) as u8);
                }
            }
        }
    }
    pixels
}

fn ghosttys_sheet(page: u32, metrics: SpriteMetrics) -> image::GrayImage {
    let SpriteMetrics {
        width,
        height,
        box_thickness,
        ..
    } = metrics;
    let file = format!("{page:x}-{width}x{height}-{box_thickness}.png");
    image::open(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/cell_sprites/ghostty_reference")
            .join(file),
    )
    .unwrap()
    .into_luma8()
}

fn cut_from(sheet: &image::GrayImage, character: char, metrics: SpriteMetrics) -> Pixels {
    let mut pixels = Pixels::around(metrics);
    let rows = pixels.values.len() / pixels.width;
    let place = u32::from(character) as usize & 0xff;
    let (left, top) = (pixels.width * (place % 16), rows * (place / 16));
    for (index, value) in pixels.values.iter_mut().enumerate() {
        let (x, y) = (index % pixels.width, index / pixels.width);
        *value = sheet.get_pixel((left + x) as u32, (top + y) as u32).0[0];
    }
    pixels
}

fn sprite_characters() -> impl Iterator<Item = char> {
    ('\0'..=char::MAX).filter(|it| is_sprite(*it))
}

#[test]
fn every_character_matches_ghosttys_own_drawing() {
    let renderer = SvgRenderer::new(Arc::new(()));
    let mut differing = Vec::new();
    for metrics in REFERENCES {
        let mut sheets = HashMap::new();
        for character in sprite_characters() {
            let page = u32::from(character) & !0xff;
            let sheet = sheets
                .entry(page)
                .or_insert_with(|| ghosttys_sheet(page, metrics));
            let ours = painted(&renderer, SpriteKind::Character(character), metrics);
            let theirs = cut_from(sheet, character, metrics);
            let worst = ours
                .values
                .iter()
                .zip(&theirs.values)
                .map(|(ours, theirs)| ours.abs_diff(*theirs))
                .max();
            let sprite = draw(SpriteKind::Character(character), metrics);
            let allowed = match sprite.drawing {
                Drawing::Boxes(_) => 0,
                Drawing::Mask { .. } => MOST_ANTIALIASING_DIFFERENCE,
            };
            if worst > Some(allowed) {
                differing.push((u32::from(character), metrics.width, worst));
            }
        }
    }
    assert!(differing.is_empty(), "{differing:#x?}");
}

fn boxes(kind: SpriteKind, metrics: SpriteMetrics) -> Vec<PixelBox> {
    match draw(kind, metrics).drawing {
        Drawing::Boxes(boxes) => boxes.into_iter().map(|(drawn, _)| drawn).collect(),
        Drawing::Mask { .. } => panic!("{kind:?} is a mask"),
    }
}

#[test]
fn a_line_and_a_full_block_are_one_box_that_reaches_the_cells_edges() {
    let metrics = reference(16, 34, 2);
    let line = PixelBox {
        left: 0,
        top: 16,
        right: 16,
        bottom: 18,
    };
    let block = PixelBox {
        left: 0,
        top: 0,
        right: 16,
        bottom: 34,
    };

    assert_eq!(boxes(SpriteKind::Character('─'), metrics), [line]);
    assert_eq!(boxes(SpriteKind::Character('█'), metrics), [block]);
}

#[test]
fn boxes_that_cross_are_one_mask_so_a_faint_colour_is_not_laid_on_twice() {
    let cross = draw(SpriteKind::Character('┼'), reference(16, 34, 2));

    assert!(matches!(cross.drawing, Drawing::Mask { .. }));
}

#[test]
fn a_curly_underline_meets_the_next_cells_and_stays_clear_of_the_text() {
    let renderer = SvgRenderer::new(Arc::new(()));
    let metrics = reference(16, 34, 2);
    let wave = painted(&renderer, SpriteKind::CurlyUnderline, metrics);
    let drawn_rows = |x: i32| -> Vec<i32> {
        let column = (x + metrics.width / 4) as usize;
        let rows = wave.values.chunks(wave.width).enumerate();
        rows.filter(|(_, row)| row[column] > 127)
            .map(|(y, _)| y as i32 - metrics.height / 4)
            .collect()
    };

    assert_eq!(drawn_rows(0), drawn_rows(metrics.width - 1));
    assert!(drawn_rows(0)[0] > drawn_rows(metrics.width / 2)[0]);
    assert!(drawn_rows(metrics.width / 2)[0] >= metrics.underline_position - 1);
}

#[test]
fn a_dashed_underline_leaves_a_gap_as_wide_as_its_dash() {
    let metrics = reference(16, 34, 2);
    let dashes: Vec<_> = boxes(SpriteKind::DashedUnderline, metrics)
        .iter()
        .map(|dash| (dash.left, dash.right))
        .collect();

    assert_eq!(dashes, [(0, 6), (12, 18)]);
}

#[test]
fn a_sprite_is_drawn_once_and_named_for_its_size() {
    let mut small = CellSprites::new(reference(8, 17, 1));
    let mut large = CellSprites::new(reference(16, 34, 2));
    let arc = SpriteKind::Character('╭');

    let place_in_memory = |sprites: &mut CellSprites| match &sprites.sprite(arc).drawing {
        Drawing::Mask { svg, .. } => svg.as_ptr(),
        boxes @ Drawing::Boxes(_) => panic!("{boxes:?}"),
    };

    assert_eq!(place_in_memory(&mut small), place_in_memory(&mut small));
    assert_ne!(small.sprite(arc).name, large.sprite(arc).name);
}
