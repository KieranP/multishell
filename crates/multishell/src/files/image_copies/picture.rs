//! A copy's bytes decoded into the picture a tab holds: by macOS on a Mac, by
//! GPUI elsewhere. See docs/design/files/image-tabs.md.

use std::sync::Arc;

#[cfg(any(not(target_os = "macos"), test))]
use gpui::{Image, ImageFormat};
use gpui::{RenderImage, SvgRenderer};
use image::{Frame, RgbaImage};

/// The longest side a copy is held at, about 36 MB of pixels at most; the
/// caption still gives the file's own size.
const DECODED_SIDE_LIMIT: u32 = 3_072;

pub(super) struct Picture {
    pub(super) held: Arc<RenderImage>,
    /// The file's own size, whatever is held.
    pub(super) width: u32,
    pub(super) height: u32,
}

#[cfg(target_os = "macos")]
pub(super) fn decoded_picture(bytes: Vec<u8>, _: &SvgRenderer) -> Option<Picture> {
    let decoded = multishell_platform::decode_picture(bytes, DECODED_SIDE_LIMIT)?;
    let held = RgbaImage::from_raw(decoded.held_width, decoded.held_height, decoded.pixels)?;
    Some(Picture {
        held: render_image(held),
        width: decoded.width,
        height: decoded.height,
    })
}

#[cfg(not(target_os = "macos"))]
pub(super) fn decoded_picture(bytes: Vec<u8>, svg: &SvgRenderer) -> Option<Picture> {
    decoded_by_gpui(bytes, svg)
}

/// `blue_first` holds blue where its type says red, as GPUI wants it.
fn render_image(blue_first: RgbaImage) -> Arc<RenderImage> {
    Arc::new(RenderImage::new(vec![Frame::new(blue_first)]))
}

#[cfg(any(not(target_os = "macos"), test))]
fn decoded_by_gpui(bytes: Vec<u8>, svg: &SvgRenderer) -> Option<Picture> {
    let image = Image::from_bytes(format_of(&bytes)?, bytes)
        .to_image_data(svg.clone())
        .ok()?;
    let size = image.size(0);
    Some(Picture {
        width: u32::try_from(size.width.0).ok()?,
        height: u32::try_from(size.height.0).ok()?,
        held: held_within_cap(image),
    })
}

/// `width` by `height` scaled to fit the cap, never up, rounded and at least a pixel.
#[cfg(any(not(target_os = "macos"), test))]
fn held_size(width: u32, height: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= DECODED_SIDE_LIMIT {
        return (width, height);
    }
    let scale = f64::from(DECODED_SIDE_LIMIT) / f64::from(longest);
    let side = |length: u32| ((f64::from(length) * scale).round() as u32).max(1);
    (side(width), side(height))
}

/// The first frame scaled down where it is past the cap; an animated copy
/// draws its first frame anyway.
#[cfg(any(not(target_os = "macos"), test))]
fn held_within_cap(image: Arc<RenderImage>) -> Arc<RenderImage> {
    let size = image.size(0);
    let (Ok(width), Ok(height)) = (u32::try_from(size.width.0), u32::try_from(size.height.0))
    else {
        return image;
    };
    let held = held_size(width, height);
    if held == (width, height) {
        return image;
    }
    let first = image
        .as_bytes(0)
        .and_then(|bytes| RgbaImage::from_raw(width, height, bytes.to_vec()));
    let Some(first) = first else {
        return image;
    };
    render_image(image::imageops::thumbnail(&first, held.0, held.1))
}

/// By the bytes, a file's name often giving another format.
#[cfg(any(not(target_os = "macos"), test))]
fn format_of(bytes: &[u8]) -> Option<ImageFormat> {
    Some(match image::guess_format(bytes).ok()? {
        image::ImageFormat::Png => ImageFormat::Png,
        image::ImageFormat::Jpeg => ImageFormat::Jpeg,
        image::ImageFormat::WebP => ImageFormat::Webp,
        image::ImageFormat::Gif => ImageFormat::Gif,
        image::ImageFormat::Bmp => ImageFormat::Bmp,
        image::ImageFormat::Tiff => ImageFormat::Tiff,
        image::ImageFormat::Ico => ImageFormat::Ico,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::encoded;
    use super::*;

    const JPEG_ON_ITS_SIDE: &[u8] =
        include_bytes!("../../../../multishell-platform/src/picture_decoding/samples/turned.jpg");

    #[test]
    fn a_held_size_fits_the_longest_side_to_the_cap_and_never_scales_up() {
        assert_eq!(held_size(800, 600), (800, 600));
        assert_eq!(held_size(6_144, 4_096), (3_072, 2_048));
        assert_eq!(held_size(10, 40_000), (1, 3_072));
    }

    #[gpui::test]
    fn gpuis_decoder_turns_a_photo_upright_and_holds_a_large_picture_at_the_cap(
        cx: &mut gpui::TestAppContext,
    ) {
        let svg = cx.update(|cx| cx.svg_renderer());
        let wide = encoded(4_000, 10, image::ImageFormat::Png);

        for (bytes, size, held_size) in [
            (JPEG_ON_ITS_SIDE.to_vec(), (32, 64), (32, 64)),
            (wide, (4_000, 10), (3_072, 8)),
        ] {
            let picture = decoded_by_gpui(bytes, &svg).unwrap();

            let held = picture.held.size(0);
            assert_eq!((picture.width, picture.height), size);
            assert_eq!((held.width.0, held.height.0), held_size);
        }
    }
}
