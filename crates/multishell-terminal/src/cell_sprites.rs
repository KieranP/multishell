//! Characters and underlines drawn by this app rather than a font, so they fill
//! their cells and join. docs/design/terminals/drawing.md says which and why.

mod blocks;
mod box_drawing;
mod braille;
mod branches;
mod canvas;
mod cell_parts;
mod corner_triangles;
mod legacy_computing;
mod legacy_supplement;
mod powerline;
mod underlines;

use std::collections::HashMap;

use gpui::SharedString;

pub(crate) use canvas::{Drawing, PixelBox};

/// What decides the shape of every sprite, in device pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SpriteMetrics {
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) box_thickness: i32,
    pub(crate) underline_position: i32,
    pub(crate) underline_thickness: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SpriteKind {
    Character(char),
    DottedUnderline,
    DashedUnderline,
    CurlyUnderline,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sprite {
    /// Names the drawing in GPUI's atlas, which panes of one size share.
    pub(crate) name: SharedString,
    pub(crate) drawing: Drawing,
}

/// The sprites a pane has shown at its cell size, each drawn once.
#[derive(Debug)]
pub(crate) struct CellSprites {
    metrics: SpriteMetrics,
    drawn: HashMap<SpriteKind, Sprite>,
}

impl CellSprites {
    pub(crate) fn new(metrics: SpriteMetrics) -> CellSprites {
        CellSprites {
            metrics,
            drawn: HashMap::new(),
        }
    }

    #[inline]
    pub(crate) fn metrics(&self) -> SpriteMetrics {
        self.metrics
    }

    pub(crate) fn sprite(&mut self, kind: SpriteKind) -> &Sprite {
        self.drawn
            .entry(kind)
            .or_insert_with(|| draw(kind, self.metrics))
    }
}

/// Whether this app draws `character`. The ranges are those of Ghostty's own
/// sprite font, which leaves out what has no plain geometric shape.
pub(crate) fn is_sprite(character: char) -> bool {
    matches!(
        u32::from(character),
        0x2500..=0x259F
            | 0x25E2..=0x25E5
            | 0x25F8..=0x25FA
            | 0x25FF
            | 0x2800..=0x28FF
            | 0xE0B0..=0xE0BF
            | 0xE0D2
            | 0xE0D4
            | 0xF5D0..=0xF60D
            | 0x1CC1B..=0x1CC1E
            | 0x1CC21..=0x1CC3F
            | 0x1CD00..=0x1CDE5
            | 0x1CE00..=0x1CE01
            | 0x1CE0B..=0x1CE0C
            | 0x1CE16..=0x1CE19
            | 0x1CE51..=0x1CEAF
            | 0x1FB00..=0x1FBAF
            | 0x1FBBD..=0x1FBBF
            | 0x1FBCE..=0x1FBEF
    )
}

fn draw(kind: SpriteKind, metrics: SpriteMetrics) -> Sprite {
    let mut canvas = canvas::Canvas::new(metrics);
    match kind {
        SpriteKind::Character(character) => draw_character(character, &mut canvas),
        SpriteKind::DottedUnderline => underlines::dotted(&mut canvas),
        SpriteKind::DashedUnderline => underlines::dashed(&mut canvas),
        SpriteKind::CurlyUnderline => underlines::curly(&mut canvas),
    }
    let SpriteMetrics {
        width,
        height,
        box_thickness,
        underline_position,
        underline_thickness,
    } = metrics;
    let name = format!(
        "cell-sprite/{kind:?}/{width}x{height}/{box_thickness}/{underline_position}/{underline_thickness}"
    );
    Sprite {
        name: name.into(),
        drawing: canvas.finish(),
    }
}

fn draw_character(character: char, canvas: &mut canvas::Canvas) {
    let draw = match u32::from(character) {
        0x2500..=0x257F => box_drawing::draw,
        0x2580..=0x259F => blocks::draw,
        0x25E2..=0x25FF => corner_triangles::draw,
        0x2800..=0x28FF => braille::draw,
        0xE0B0..=0xE0D4 => powerline::draw,
        0xF5D0..=0xF60D => branches::draw,
        0x1CC1B..=0x1CEAF => legacy_supplement::draw,
        0x1FB00..=0x1FBEF => legacy_computing::draw,
        _ => return,
    };
    draw(character, canvas);
}

#[cfg(test)]
mod tests;
