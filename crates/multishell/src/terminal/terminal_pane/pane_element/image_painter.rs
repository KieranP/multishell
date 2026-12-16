//! Paints the images programs placed on the grid.

use gpui::{Bounds, ContentMask, Corners, Pixels, Point, Window, point, px, size};
use libghostty_vt::render::ImageLayer;

use super::PaintState;
use crate::app::log_error;
use crate::terminal::frame::{IMAGE_BORDER, PlacedImage};
use crate::terminal::grid_geometry::CellMetrics;

/// One at a time and in no layer, which would draw those that overlap in any
/// order. An image past the grid is drawn over the padding, as in Ghostty.
pub(super) fn paint_images(
    state: &PaintState,
    layer: ImageLayer,
    grid_origin: Point<Pixels>,
    window: &mut Window,
) {
    let mut images = state.frame.images.iter().filter(|it| it.layer == layer);
    let Some(first) = images.next() else {
        return;
    };
    let pane = ContentMask {
        bounds: state.layout.bounds,
    };
    window.with_content_mask(Some(pane), |window| {
        for image in std::iter::once(first).chain(images) {
            let (drawn, whole) = image_bounds(image, grid_origin, state.layout.cell);
            let pixels = image.pixels.clone();
            let square = Corners::default();
            if let Err(error) = window.paint_image(drawn, whole, square, pixels, 0, false) {
                log_error("painting an image in a terminal", &error);
            }
        }
    });
}

/// Where the part of the image that shows goes, and where all its pixels, with
/// the border around them, would be at that size.
fn image_bounds(
    image: &PlacedImage,
    grid_origin: Point<Pixels>,
    cell: CellMetrics,
) -> (Bounds<Pixels>, Bounds<Pixels>) {
    let points = |pixels: u32| cell.points(pixels as i32);
    let origin = grid_origin
        + point(
            px(image.column as f32 * cell.width + points(image.offset.0)),
            px(image.row as f32 * cell.height + points(image.offset.1)),
        );
    let drawn = Bounds::new(
        origin,
        size(px(points(image.size.0)), px(points(image.size.1))),
    );
    let source = image.source;
    let across = drawn.size.width / source.width.max(1) as f32;
    let down = drawn.size.height / source.height.max(1) as f32;
    let kept = image.pixels.size(0).map(|side| i32::from(side) as f32);
    let inner = |side: f32| (side - 2.0 * IMAGE_BORDER as f32).max(1.0);
    let kept_pixel = size(
        across * (source.image_size.0 as f32 / inner(kept.width)),
        down * (source.image_size.1 as f32 / inner(kept.height)),
    );
    let border = IMAGE_BORDER as f32;
    let whole = Bounds::new(
        origin
            - point(
                across * source.left as f32 + kept_pixel.width * border,
                down * source.top as f32 + kept_pixel.height * border,
            ),
        size(
            kept_pixel.width * kept.width,
            kept_pixel.height * kept.height,
        ),
    );
    (drawn, whole)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gpui::RenderImage;
    use image::{Frame, RgbaImage};

    use super::*;
    use crate::terminal::config::MetricAdjustments;
    use crate::terminal::frame::ImageSource;
    use crate::terminal::grid_geometry::FaceMetrics;

    #[test]
    fn a_part_of_an_image_is_placed_so_the_rest_would_run_past_its_cells() {
        let face = FaceMetrics {
            advance: 16.0,
            ascent: 26.0,
            descent: 6.0,
        };
        let cell = CellMetrics::new(face, &MetricAdjustments::default(), 2.0);
        let image = PlacedImage {
            layer: ImageLayer::AboveText,
            column: 3,
            row: -1,
            offset: (4, 2),
            size: (40, 20),
            source: ImageSource {
                left: 10,
                top: 5,
                width: 20,
                height: 10,
                image_size: (100, 50),
            },
            pixels: Arc::new(RenderImage::new([Frame::new(RgbaImage::new(52, 27))])),
        };

        let (drawn, whole) = image_bounds(&image, point(px(10.0), px(20.0)), cell);

        assert_eq!(drawn.origin, point(px(36.0), px(5.0)));
        assert_eq!(drawn.size, size(px(20.0), px(10.0)));
        let half_sized_with_border = size(px(104.0), px(54.0));
        assert_eq!(whole.origin, point(px(24.0), px(-2.0)));
        assert_eq!(whole.size, half_sized_with_border);
    }
}
