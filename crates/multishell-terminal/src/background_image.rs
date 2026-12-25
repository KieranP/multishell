//! The image of the user's Ghostty file behind every pane: read once for all of them, then placed.

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{App, Bounds, Global, Pixels, RenderImage, Size, point, px, size};
use image::{Frame, ImageReader, Rgba, RgbaImage};
use multishell_core::process_log::log_error;

use super::config::{BackgroundImage, ImageFit};
use super::loaded_settings::LoadedSettings;
use super::screen::shrunk_to_draw;

/// A small image repeated over a pane would be painted thousands of times a frame.
const SHORTEST_REPEATED_SIDE: u32 = 512;

/// What was last asked for, and its pixels once read.
#[derive(Default)]
struct SharedImage {
    wanted: Option<WantedImage>,
    pixels: Option<Arc<RenderImage>>,
}

impl Global for SharedImage {}

#[derive(Clone, Debug, PartialEq)]
struct WantedImage {
    path: PathBuf,
    opacity: f32,
    is_tiled: bool,
}

/// Called each time the settings are read; reads a file only where another is named.
pub(super) fn follow_background_image(cx: &mut App) {
    let settings = &cx.global::<LoadedSettings>().settings;
    let image = &settings.background_image;
    let opacity = (image.opacity * settings.background_opacity).min(1.0);
    let wanted = image.path.clone().map(|path| WantedImage {
        path,
        opacity,
        is_tiled: image.repeats && image.fit == ImageFit::Unscaled,
    });
    if cx.default_global::<SharedImage>().wanted == wanted {
        return;
    }
    cx.set_global(SharedImage {
        wanted: wanted.clone(),
        pixels: None,
    });
    let Some(asked) = wanted.clone() else {
        return;
    };
    let reading = cx.background_executor().spawn(async move { read(&asked) });
    cx.spawn(async move |cx| {
        let pixels = match reading.await {
            Ok(pixels) => Arc::new(pixels),
            Err(error) => return log_error("reading the terminal's background image", &error),
        };
        cx.update(|cx| {
            if cx.global::<SharedImage>().wanted == wanted {
                cx.global_mut::<SharedImage>().pixels = Some(pixels);
                cx.refresh_windows();
            }
        });
    })
    .detach();
}

/// The image's pixels once read, and every place they go in `pane` at `scale`
/// device pixels to a point.
pub fn image_behind(
    pane: Bounds<Pixels>,
    scale: f32,
    settings: &BackgroundImage,
    cx: &App,
) -> Option<(Arc<RenderImage>, Vec<Bounds<Pixels>>)> {
    let pixels = cx.try_global::<SharedImage>()?.pixels.clone()?;
    let unscaled = pixels
        .size(0)
        .map(|side| px(i32::from(side) as f32 / scale));
    let places = placed(pane, unscaled, settings);
    Some((pixels, places))
}

/// GPUI takes its pixels blue first and gives an image no opacity, so both are done here.
fn read(wanted: &WantedImage) -> Result<RenderImage, image::ImageError> {
    let whole = ImageReader::open(&wanted.path)?
        .with_guessed_format()?
        .decode()?;
    let mut pixels: RgbaImage = shrunk_to_draw(whole.into_rgba8());
    for Rgba([red, _, blue, alpha]) in pixels.pixels_mut() {
        std::mem::swap(red, blue);
        *alpha = (f32::from(*alpha) * wanted.opacity).round() as u8;
    }
    if wanted.is_tiled {
        pixels = tiled(&pixels);
    }
    Ok(RenderImage::new([Frame::new(pixels)]))
}

/// Joined an odd number of times each way, so one copy is still in the middle.
fn tiled(one: &RgbaImage) -> RgbaImage {
    let (width, height) = one.dimensions();
    let copies = |side: u32| SHORTEST_REPEATED_SIDE.div_ceil(side.max(1)) | 1;
    RgbaImage::from_fn(width * copies(width), height * copies(height), |x, y| {
        *one.get_pixel(x % width, y % height)
    })
}

/// Every place the image goes in a pane, from its size in points unscaled.
fn placed(
    pane: Bounds<Pixels>,
    image: Size<Pixels>,
    settings: &BackgroundImage,
) -> Vec<Bounds<Pixels>> {
    if image.width <= px(0.0) || image.height <= px(0.0) {
        return Vec::new();
    }
    let (across, down) = (
        pane.size.width / image.width,
        pane.size.height / image.height,
    );
    let drawn = match settings.fit {
        ImageFit::Stretch => pane.size,
        ImageFit::Contain => image.map(|side| side * across.min(down)),
        ImageFit::Cover => image.map(|side| side * across.max(down)),
        ImageFit::Unscaled => image,
    };
    let first = pane.origin
        + point(
            (pane.size.width - drawn.width) * settings.position.across,
            (pane.size.height - drawn.height) * settings.position.down,
        );
    if !settings.repeats {
        return vec![Bounds::new(first, drawn)];
    }
    let starts = |first: Pixels, length: Pixels, from: Pixels, to: Pixels| {
        let before = ((first - from) / length).ceil().max(0.0);
        let start = first - length * before;
        let count = ((to - start) / length).ceil().max(0.0) as usize;
        (0..count).map(move |index| start + length * index as f32)
    };
    let rows = starts(first.y, drawn.height, pane.top(), pane.bottom());
    rows.flat_map(|y| {
        starts(first.x, drawn.width, pane.left(), pane.right())
            .map(move |x| Bounds::new(point(x, y), size(drawn.width, drawn.height)))
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(image: (f32, f32), settings: &BackgroundImage) -> Vec<(f32, f32, f32, f32)> {
        let pane = Bounds::new(point(px(10.0), px(0.0)), size(px(100.0), px(50.0)));
        placed(pane, size(px(image.0), px(image.1)), settings)
            .into_iter()
            .map(|it| {
                (
                    it.left().into(),
                    it.top().into(),
                    it.size.width.into(),
                    it.size.height.into(),
                )
            })
            .collect()
    }

    fn fitted(fit: ImageFit) -> BackgroundImage {
        BackgroundImage {
            fit,
            ..BackgroundImage::default()
        }
    }

    #[test]
    fn an_image_is_fitted_whole_over_all_of_the_pane_or_at_its_own_size() {
        let of = |fit| places((10.0, 10.0), &fitted(fit));
        assert_eq!(of(ImageFit::Contain), [(35.0, 0.0, 50.0, 50.0)]);
        assert_eq!(of(ImageFit::Cover), [(10.0, -25.0, 100.0, 100.0)]);
        assert_eq!(of(ImageFit::Stretch), [(10.0, 0.0, 100.0, 50.0)]);
        assert_eq!(of(ImageFit::Unscaled), [(55.0, 20.0, 10.0, 10.0)]);
    }

    #[test]
    fn a_small_repeated_image_is_joined_into_a_large_one_with_a_copy_in_the_middle() {
        let one = RgbaImage::from_fn(5, 600, |x, _| Rgba([x as u8, 0, 0, 255]));
        let joined = tiled(&one);
        assert_eq!(joined.dimensions(), (5 * 103, 600));
        assert_eq!(joined.get_pixel(5 * 51 + 2, 300), one.get_pixel(2, 300));
    }

    #[test]
    fn a_repeated_image_covers_the_pane_on_both_sides_of_its_place() {
        let repeated = BackgroundImage {
            repeats: true,
            ..fitted(ImageFit::Unscaled)
        };
        let places = places((40.0, 50.0), &repeated);
        let lefts: Vec<f32> = places.iter().map(|it| it.0).collect();
        assert_eq!(lefts, [0.0, 40.0, 80.0]);
    }
}
