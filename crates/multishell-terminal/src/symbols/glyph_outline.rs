//! A glyph's shape as its font file has it, which GPUI does not pass on.

use skrifa::instance::{LocationRef, Size};
use skrifa::metrics::BoundingBox;
use skrifa::outline::DrawSettings;
use skrifa::outline::pen::ControlBoundsPen;
use skrifa::{FontRef, GlyphId, MetadataProvider};

use super::fit_rule::GlyphBox;
use crate::cell_sprites::{Drawing, PixelBox};
use crate::svg_path::{Outline, svg_document};

/// One face of a font file.
#[derive(Clone, Copy)]
pub(super) struct FaceData<'a> {
    pub(super) file: &'a [u8],
    pub(super) index: u32,
}

/// What a face has for a character.
pub(super) enum FaceGlyph {
    Missing,
    /// A picture or in colours, which only GPUI draws.
    NotAnOutline,
    Outline(GlyphOutline),
}

pub(super) struct GlyphOutline {
    /// In the font's units, up being up.
    path: Outline,
    bounds: BoundingBox,
    units_per_em: f64,
}

impl FaceData<'_> {
    pub(super) fn glyph(self, character: char) -> FaceGlyph {
        let Ok(font) = FontRef::from_index(self.file, self.index) else {
            return FaceGlyph::Missing;
        };
        let Some(glyph) = font.charmap().map(character) else {
            return FaceGlyph::Missing;
        };
        if font.color_glyphs().get(glyph).is_some() {
            return FaceGlyph::NotAnOutline;
        }
        GlyphOutline::read(&font, glyph).map_or(FaceGlyph::NotAnOutline, FaceGlyph::Outline)
    }
}

impl GlyphOutline {
    fn read(font: &FontRef<'_>, glyph: GlyphId) -> Option<GlyphOutline> {
        let (unscaled, as_designed) = (Size::unscaled(), LocationRef::default());
        let outline = font.outline_glyphs().get(glyph)?;
        let mut path = Outline::default();
        let mut extent = ControlBoundsPen::new();
        outline
            .draw(DrawSettings::unhinted(unscaled, as_designed), &mut path)
            .ok()?;
        outline
            .draw(DrawSettings::unhinted(unscaled, as_designed), &mut extent)
            .ok()?;
        let bounds = extent.bounding_box()?;
        let units_per_em = font.metrics(unscaled, as_designed).units_per_em;
        let is_drawable =
            bounds.x_max > bounds.x_min && bounds.y_max > bounds.y_min && units_per_em > 0;
        is_drawable.then(|| GlyphOutline {
            path,
            bounds,
            units_per_em: f64::from(units_per_em),
        })
    }

    fn width(&self) -> f64 {
        f64::from(self.bounds.x_max - self.bounds.x_min)
    }

    fn height(&self) -> f64 {
        f64::from(self.bounds.y_max - self.bounds.y_min)
    }

    /// Its own size and place in a cell, the font being `em` pixels to the em.
    pub(super) fn unfitted(&self, em: f64, baseline: f64) -> GlyphBox {
        let pixels = |units: f64| units * em / self.units_per_em;
        GlyphBox {
            left: pixels(self.bounds.x_min.into()),
            bottom: baseline + pixels(self.bounds.y_min.into()),
            width: pixels(self.width()),
            height: pixels(self.height()),
        }
    }

    /// Drawn to fill `place`, in a cell `cell_height` pixels tall.
    pub(super) fn drawn(&self, place: GlyphBox, cell_height: f64) -> Drawing {
        let top = cell_height - place.bottom - place.height;
        let area = PixelBox {
            left: place.left.floor() as i32,
            top: top.floor() as i32,
            right: (place.left + place.width).ceil() as i32,
            bottom: (top + place.height).ceil() as i32,
        };
        let across = place.width / self.width();
        let down = place.height / self.height();
        let x = place.left - across * f64::from(self.bounds.x_min);
        let y = top + down * f64::from(self.bounds.y_max);
        let shape = format!(
            r#"<path transform="matrix({across} 0 0 {} {x} {y})" d="{}"/>"#,
            -down,
            self.path.data(),
        );
        let svg = svg_document(area, &shape);
        Drawing::Mask { svg, area }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal_font::EMBEDDED_SYMBOLS;
    use multishell_ui::appearance::EMBEDDED_REGULAR;

    const SYMBOLS: FaceData<'static> = FaceData {
        file: EMBEDDED_SYMBOLS,
        index: 0,
    };

    fn outline(face: FaceData<'_>, character: char) -> Option<GlyphOutline> {
        match face.glyph(character) {
            FaceGlyph::Outline(outline) => Some(outline),
            _ => None,
        }
    }

    #[test]
    fn a_glyph_is_measured_as_ghostty_measures_it() {
        let light_bulb = outline(SYMBOLS, '\u{ea61}').unwrap().unfitted(16.0, 5.0);

        let expected = GlyphBox {
            left: 3.015625,
            bottom: 3.765625,
            width: 9.015625,
            height: 13.015625,
        };
        assert_eq!(light_bulb, expected);
    }

    #[test]
    fn a_character_a_face_lacks_is_told_from_one_with_nothing_to_draw() {
        let regular = FaceData {
            file: EMBEDDED_REGULAR,
            index: 0,
        };

        assert!(matches!(regular.glyph('\u{f07b}'), FaceGlyph::Missing));
        assert!(matches!(regular.glyph(' '), FaceGlyph::NotAnOutline));
        assert!(outline(regular, '→').is_some());
    }

    #[test]
    fn a_drawing_covers_the_whole_pixels_its_place_touches() {
        let folder = outline(SYMBOLS, '\u{f07b}').unwrap();
        let place = GlyphBox {
            left: 0.5,
            bottom: 4.25,
            width: 9.0,
            height: 8.0,
        };

        let Drawing::Mask { svg, area } = folder.drawn(place, 22.0) else {
            panic!("not a mask");
        };

        let expected = PixelBox {
            left: 0,
            top: 9,
            right: 10,
            bottom: 18,
        };
        assert_eq!(area, expected);
        assert!(svg.contains(r#"viewBox="0 9 10 9""#), "{svg}");
    }
}
