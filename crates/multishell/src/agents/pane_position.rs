//! Which pane of a split tab a card or row is: the split glyph and its number.

use gpui::{AnyElement, Hsla, SharedString, div, prelude::*, px, svg};
use multishell_ui::appearance::{MEDIUM_WEIGHT, MONOSPACED_FAMILY};
use multishell_ui::icons::Icon;
use multishell_ui::metrics::Metrics;
use multishell_ui::sized_text::SizedText;
use multishell_ui::text_width::{TextFace, TextWidth};

const POSITION_GAP: f32 = 3.0;

const POSITION_GLYPH: Icon = Icon::SplitRight;

fn glyph_width(metrics: Metrics) -> f32 {
    position_glyph_size(metrics) * POSITION_GLYPH.aspect_ratio()
}

pub(crate) fn position_badge(number: usize, color: Hsla, metrics: Metrics) -> AnyElement {
    div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(POSITION_GAP))
        .font_family(MONOSPACED_FAMILY)
        .font_weight(MEDIUM_WEIGHT)
        .sized_text(metrics.small())
        .text_color(color)
        .child(
            svg()
                .path(POSITION_GLYPH.thin_path())
                .w(px(glyph_width(metrics)))
                .h(px(position_glyph_size(metrics)))
                .text_color(color),
        )
        .child(SharedString::from(number.to_string()))
        .into_any_element()
}

pub(crate) fn position_badge_width(number: usize, metrics: Metrics, width_of: TextWidth) -> f32 {
    glyph_width(metrics)
        + POSITION_GAP
        + width_of(&number.to_string(), TextFace::Monospaced, metrics.small())
}

/// The split glyph beside a pane's number.
fn position_glyph_size(metrics: Metrics) -> f32 {
    metrics.badge() - 2.0
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gpui::{AssetSource, SvgRenderer};
    use multishell_ui::icons::Icons;

    use super::*;

    #[test]
    fn the_split_glyphs_strokes_are_as_thin_as_apples() {
        const APPLES_STROKE: f32 = 0.63;
        let bytes = Icons.load(&POSITION_GLYPH.thin_path()).unwrap().unwrap();
        let image = SvgRenderer::new(Arc::new(Icons))
            .render_single_frame(&bytes, 10.0)
            .unwrap();
        let (width, height) = (
            image.size(0).width.0 as usize,
            image.size(0).height.0 as usize,
        );
        let alphas = image.as_bytes(0).unwrap().iter().skip(3).step_by(4);
        let left_wall = alphas.skip(height / 4 * width).take(width / 4);
        let painted = left_wall
            .map(|alpha| f32::from(*alpha) / 255.0)
            .sum::<f32>();

        let points_per_pixel = position_glyph_size(Metrics::new(13.0)) / height as f32;
        let stroke = painted * points_per_pixel;
        assert!((stroke - APPLES_STROKE).abs() < 0.1, "{stroke} points");
    }
}
