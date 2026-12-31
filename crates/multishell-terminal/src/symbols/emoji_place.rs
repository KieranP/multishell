//! The size and place to have GPUI paint an emoji at, for it to come out as
//! Ghostty draws one: as large as its cells allow, in the middle of them.

use gpui::{FontId, WindowTextSystem, px};

use super::fit_rule::{FitRule, GlyphBox, SymbolMetrics};

/// GPUI measures a glyph by one character, which a joined emoji has not got.
const ANY_EMOJI: char = '😀';
/// Of Apple's emoji font at 16 points and under, in ems.
const APPLE_EMOJI_WIDTH: f64 = 1.25;

/// The space a font gives an emoji, in ems from where it is painted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct EmojiBox {
    left: f64,
    bottom: f64,
    width: f64,
    height: f64,
    is_from_apples_font: bool,
}

/// In points, from the top left of an emoji's first cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct EmojiPlace {
    pub(crate) font_size: f32,
    pub(crate) left: f32,
    pub(crate) baseline: f32,
}

impl EmojiBox {
    /// Of `text`, which `font` draws. `None` where the font has letters: GPUI
    /// calls all glyphs of a font emoji where some of them have colours.
    pub(crate) fn measured(
        text: &str,
        font: FontId,
        text_system: &WindowTextSystem,
    ) -> Option<EmojiBox> {
        let one_em = px(1.0);
        if text_system.advance(font, one_em, 'm').is_ok() {
            return None;
        }
        let bounds = |character| text_system.typographic_bounds(font, one_em, character).ok();
        let any_emoji = bounds(ANY_EMOJI);
        let mut characters = text.chars();
        let first = characters.next()?;
        let measured = match characters.next() {
            None => bounds(first),
            Some(_) => any_emoji.or_else(|| bounds(first)),
        }?;
        // On Linux GPUI measures from the baseline up, whatever is under it.
        let bottom = if cfg!(target_os = "linux") {
            -text_system.descent(font, one_em).abs()
        } else {
            measured.origin.y
        };
        let ems = |length| f64::from(f32::from(length));
        let emoji = EmojiBox {
            left: ems(measured.origin.x),
            bottom: ems(bottom),
            width: ems(measured.size.width),
            height: ems(measured.size.height),
            is_from_apples_font: cfg!(target_os = "macos")
                && any_emoji
                    .is_some_and(|it| (ems(it.size.width) - APPLE_EMOJI_WIDTH).abs() < 0.001),
        };
        (emoji.width > 0.0 && emoji.height > 0.0).then_some(emoji)
    }

    /// `cells` being free for it.
    pub(super) fn placed(self, metrics: &SymbolMetrics, cells: u8) -> EmojiPlace {
        let unfitted = GlyphBox {
            left: 0.0,
            bottom: 0.0,
            width: self.width * metrics.em,
            height: self.height * metrics.em,
        };
        let fitted = FitRule::EMOJI.fitted(unfitted, metrics, cells);
        let em = fitted.width / self.width;
        let em_in_points = em / metrics.scale;
        let font_size = if self.is_from_apples_font {
            apple_emoji_size(em_in_points)
        } else {
            em_in_points
        };
        let middle_above_baseline = (self.bottom + self.height / 2.0) * font_size;
        let middle = metrics.cell_height - (fitted.bottom + fitted.height / 2.0);
        EmojiPlace {
            font_size: font_size as f32,
            left: ((fitted.left - self.left * em) / metrics.scale) as f32,
            baseline: (middle / metrics.scale + middle_above_baseline) as f32,
        }
    }
}

/// The size to ask for to get glyphs of `size`, both in points. Core Text draws
/// this font a quarter larger up to 16, less so up to 24, and as asked past it.
fn apple_emoji_size(size: f64) -> f64 {
    let grown = APPLE_EMOJI_WIDTH * size;
    match grown {
        ..=20.0 => size,
        ..24.0 => 16.0 + 2.0 * (grown - 20.0),
        _ => grown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::MetricAdjustments;
    use crate::grid_geometry::{CellMetrics, FaceMetrics};

    /// JetBrains Mono at 13 points.
    fn metrics(scale: f32) -> SymbolMetrics {
        let em = 13.0 * scale;
        let face = FaceMetrics {
            advance: 0.6 * em,
            ascent: 1.02 * em,
            descent: 0.3 * em,
        };
        let adjustments = MetricAdjustments::default();
        let cell = CellMetrics::new(face, &adjustments, scale);
        SymbolMetrics::new(cell, em, 0.73 * em, &adjustments)
    }

    const NOTO: EmojiBox = EmojiBox {
        left: 0.0,
        bottom: -0.244,
        width: 1.245,
        height: 1.172,
        is_from_apples_font: false,
    };

    #[track_caller]
    fn assert_near(actual: f32, expected: f32) {
        assert!((actual - expected).abs() < 0.01, "{actual}, not {expected}");
    }

    #[test]
    fn it_fills_its_cells_but_for_a_sliver_at_each_side() {
        let metrics = metrics(2.0);

        let in_two = NOTO.placed(&metrics, 2);
        let in_one = NOTO.placed(&metrics, 1);

        assert_near(in_two.font_size * 1.245, 1.95 * 7.8);
        assert_near(in_one.font_size * 1.245, 0.95 * 7.8);
    }

    #[test]
    fn it_is_in_the_middle_of_all_its_cells() {
        let metrics = metrics(2.0);
        for (cells, across) in [(1, 8.0), (2, 16.0)] {
            let place = NOTO.placed(&metrics, cells);

            assert_near(place.left + place.font_size * 1.245 / 2.0, across / 2.0);
            let middle = place.baseline - place.font_size * (1.172 / 2.0 - 0.244);
            assert!((middle - 17.0 / 2.0).abs() < 0.5, "{middle}");
        }
    }

    #[test]
    fn it_is_as_many_points_large_on_a_screen_of_any_scale() {
        let sizes = [1.0, 2.0].map(|scale| NOTO.placed(&metrics(scale), 2).font_size);

        assert_near(sizes[0], sizes[1]);
    }

    #[test]
    fn apples_font_is_asked_for_the_size_it_draws_as_large_as_the_one_wanted() {
        for (wanted, asked) in [(10.0, 10.0), (16.0, 16.0), (17.6, 20.0), (19.2, 24.0)] {
            assert!((apple_emoji_size(wanted) - asked).abs() < 0.001, "{wanted}");
        }
        assert_eq!(apple_emoji_size(32.0), 40.0);
    }
}
