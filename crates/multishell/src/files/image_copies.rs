//! An image tab's copies: the file on disk and its committed copy, decoded
//! off the main thread. See Docs/design/files/image-tabs.md.

use std::path::Path;
use std::sync::Arc;

use gpui::{Image, ImageFormat, RenderImage, SvgRenderer};
use image::Frame;

use super::file_tab::byte_size;
use crate::words::t;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ImageSide {
    Before,
    After,
}

/// One decoded copy, captioned with its size, and its side where there are two.
#[derive(Clone)]
pub(crate) struct ImageCopy {
    pub(crate) image: Arc<RenderImage>,
    pub(crate) width: u32,
    pub(crate) height: u32,
    size: String,
    pub(crate) side: Option<ImageSide>,
}

impl ImageCopy {
    /// The decoded picture's bytes, all of it that is kept.
    pub(crate) fn memory(&self) -> u64 {
        (0..self.image.frame_count())
            .filter_map(|frame| self.image.as_bytes(frame))
            .map(|bytes| bytes.len() as u64)
            .sum()
    }

    pub(crate) fn caption(&self) -> String {
        match self.side {
            Some(ImageSide::Before) => t!("file-image-before", size = self.size.as_str()),
            Some(ImageSide::After) => t!("file-image-after", size = self.size.as_str()),
            None => self.size.clone(),
        }
    }
}

/// The copies drawn side by side, committed first, labelled only where both
/// are there and their bytes differ.
fn shown_sides(
    on_disk: Option<Vec<u8>>,
    committed: Option<Vec<u8>>,
) -> Vec<(Vec<u8>, Option<ImageSide>)> {
    match (committed, on_disk) {
        (Some(committed), Some(on_disk)) if committed != on_disk => vec![
            (committed, Some(ImageSide::Before)),
            (on_disk, Some(ImageSide::After)),
        ],
        (_, Some(on_disk)) => vec![(on_disk, None)],
        (Some(committed), None) => vec![(committed, None)],
        (None, None) => Vec::new(),
    }
}

fn size_caption(width: u32, height: u32, bytes: usize) -> String {
    t!(
        "file-image-size",
        width = width,
        height = height,
        size = byte_size(u64::try_from(bytes).unwrap_or(u64::MAX))
    )
}

/// The copies that decode; one that does not is left out. Blocking.
pub(crate) fn decoded_copies(
    path: &str,
    on_disk: Option<Vec<u8>>,
    committed: Option<Vec<u8>>,
    svg: &SvgRenderer,
) -> Vec<ImageCopy> {
    let Some(format) = image_format(path) else {
        return Vec::new();
    };
    shown_sides(on_disk, committed)
        .into_iter()
        .filter_map(|(bytes, side)| {
            let length = bytes.len();
            let image = Image::from_bytes(format, bytes)
                .to_image_data(svg.clone())
                .ok()?;
            let size = image.size(0);
            let image = held_within_cap(image);
            let (width, height) = (
                u32::try_from(size.width.0).ok()?,
                u32::try_from(size.height.0).ok()?,
            );
            Some(ImageCopy {
                image,
                width,
                height,
                size: size_caption(width, height, length),
                side,
            })
        })
        .collect()
}

/// The longest side a copy is held at, about 36 MB of pixels at most; the
/// caption still gives the file's own size.
const DECODED_SIDE_LIMIT: u32 = 3_072;

/// `width` by `height` scaled to fit the cap, never up, rounded and at least a pixel.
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
        .and_then(|bytes| image::RgbaImage::from_raw(width, height, bytes.to_vec()));
    let Some(first) = first else {
        return image;
    };
    let scaled = image::imageops::thumbnail(&first, held.0, held.1);
    Arc::new(RenderImage::new(vec![Frame::new(scaled)]))
}

/// The copy on disk alone, which a tab whose file goes keeps showing.
pub(crate) fn last_copy_on_disk(copies: &[ImageCopy]) -> Vec<ImageCopy> {
    copies
        .iter()
        .filter(|copy| copy.side != Some(ImageSide::Before))
        .take(1)
        .map(|copy| ImageCopy {
            side: None,
            ..copy.clone()
        })
        .collect()
}

pub(crate) fn image_format(path: &str) -> Option<ImageFormat> {
    let extension = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
    Some(match extension.as_str() {
        "png" => ImageFormat::Png,
        "jpg" | "jpeg" => ImageFormat::Jpeg,
        "webp" => ImageFormat::Webp,
        "gif" => ImageFormat::Gif,
        "bmp" => ImageFormat::Bmp,
        "tif" | "tiff" => ImageFormat::Tiff,
        "ico" => ImageFormat::Ico,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sides(on_disk: Option<&[u8]>, committed: Option<&[u8]>) -> Vec<Option<ImageSide>> {
        shown_sides(on_disk.map(<[u8]>::to_vec), committed.map(<[u8]>::to_vec))
            .into_iter()
            .map(|(_, side)| side)
            .collect()
    }

    #[test]
    fn two_differing_copies_show_committed_before_and_disk_after() {
        assert_eq!(
            sides(Some(b"new"), Some(b"old")),
            [Some(ImageSide::Before), Some(ImageSide::After)]
        );
    }

    #[test]
    fn matching_copies_or_one_copy_show_once_unlabelled() {
        assert_eq!(sides(Some(b"same"), Some(b"same")), [None]);
        assert_eq!(sides(Some(b"new"), None), [None]);
        assert_eq!(sides(None, Some(b"old")), [None]);
        assert!(sides(None, None).is_empty());
    }

    #[test]
    fn a_caption_gives_pixels_and_bytes_and_names_its_side_among_two() {
        let copy = |side| ImageCopy {
            image: Arc::new(RenderImage::new(Vec::new())),
            width: 160,
            height: 100,
            size: size_caption(160, 100, 17_000),
            side,
        };

        assert_eq!(copy(None).caption(), "160 × 100 pixels, 17 KB");
        assert_eq!(
            copy(Some(ImageSide::Before)).caption(),
            "Before: 160 × 100 pixels, 17 KB"
        );
    }

    #[test]
    fn a_held_size_fits_the_longest_side_to_the_cap_and_never_scales_up() {
        assert_eq!(held_size(800, 600), (800, 600));
        assert_eq!(held_size(6_144, 4_096), (3_072, 2_048));
        assert_eq!(held_size(10, 40_000), (1, 3_072));
    }

    #[test]
    fn an_image_is_decoded_by_its_name() {
        assert!(matches!(image_format("a/b.PNG"), Some(ImageFormat::Png)));
        assert!(image_format("a/b.heic").is_none());
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(width, height)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        bytes.into_inner()
    }

    #[gpui::test]
    fn a_copy_past_the_decode_cap_is_held_at_the_cap_and_captioned_at_its_own_size(
        cx: &mut gpui::TestAppContext,
    ) {
        let svg = cx.update(|cx| cx.svg_renderer());

        let copies = decoded_copies("big.png", Some(png(4_000, 10)), None, &svg);

        let held = copies[0].image.size(0);
        assert_eq!((held.width.0, held.height.0), (3_072, 8));
        assert_eq!((copies[0].width, copies[0].height), (4_000, 10));
    }
}
