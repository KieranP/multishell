//! An image tab's copies: the file on disk and its committed copy, decoded
//! off the main thread. See Docs/design/files/image-tabs.md.

use std::sync::Arc;

use gpui::{Image, ImageFormat, RenderImage, SvgRenderer};
use image::Frame;
use multishell_daemon::{CommittedImage, ImageBytes};

use super::file_tab::byte_size;
use crate::words::t;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ImageSide {
    Before,
    After,
}

/// One decoded copy and the size its caption gives.
#[derive(Clone)]
pub(crate) struct ImageCopy {
    pub(crate) image: Arc<RenderImage>,
    pub(crate) width: u32,
    pub(crate) height: u32,
    size: String,
}

impl ImageCopy {
    /// The decoded picture's bytes, all of it that is kept.
    fn memory(&self) -> u64 {
        (0..self.image.frame_count())
            .filter_map(|frame| self.image.as_bytes(frame))
            .map(|bytes| bytes.len() as u64)
            .sum()
    }

    pub(crate) fn caption(&self, side: Option<ImageSide>) -> String {
        match side {
            Some(ImageSide::Before) => t!("file-image-before", size = self.size.as_str()),
            Some(ImageSide::After) => t!("file-image-after", size = self.size.as_str()),
            None => self.size.clone(),
        }
    }
}

/// The copies an image tab holds, both the same picture where the file is as
/// committed.
#[derive(Clone, Default)]
pub(crate) struct ImageCopies {
    on_disk: Option<ImageCopy>,
    committed: Option<ImageCopy>,
}

impl ImageCopies {
    /// The copies drawn side by side, committed first, a side named only where
    /// both are there and differ.
    pub(crate) fn drawn(&self) -> Vec<(&ImageCopy, Option<ImageSide>)> {
        match (&self.committed, &self.on_disk) {
            (Some(committed), Some(on_disk)) if !Arc::ptr_eq(&committed.image, &on_disk.image) => {
                vec![
                    (committed, Some(ImageSide::Before)),
                    (on_disk, Some(ImageSide::After)),
                ]
            }
            (_, Some(on_disk)) => vec![(on_disk, None)],
            (Some(committed), None) => vec![(committed, None)],
            (None, None) => Vec::new(),
        }
    }

    /// A picture both copies share counts once.
    pub(crate) fn memory(&self) -> u64 {
        self.drawn().iter().map(|(copy, _)| copy.memory()).sum()
    }

    /// What a tab keeps showing once its file goes; `None` where it showed no
    /// copy on disk.
    pub(crate) fn kept_once_gone(&self) -> Option<ImageCopies> {
        self.on_disk.clone().map(|on_disk| ImageCopies {
            on_disk: Some(on_disk),
            committed: None,
        })
    }
}

/// A read's copies, decoded off the main thread.
pub(crate) struct ReadCopies {
    on_disk: Option<ImageCopy>,
    /// `None` where git could not read it.
    committed: Option<Option<ImageCopy>>,
}

impl ReadCopies {
    pub(crate) fn is_committed_copy_unread(&self) -> bool {
        self.committed.is_none()
    }

    /// The copies to draw, the committed one of `last` standing in for one git
    /// could not read; `None` where that leaves nothing the read can vouch for.
    pub(crate) fn after(self, last: Option<&ImageCopies>) -> Option<ImageCopies> {
        let committed = match self.committed {
            Some(committed) => committed,
            None => last?.committed.clone(),
        };
        (self.on_disk.is_some() || committed.is_some()).then_some(ImageCopies {
            on_disk: self.on_disk,
            committed,
        })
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

/// The length of a file named as an image whose bytes are none this app draws.
#[derive(Debug, PartialEq)]
pub(crate) struct UndecodedLength(pub(crate) u64);

/// The copies decoded. A committed copy that is no image is left out beside a
/// file that is one. Blocking.
pub(crate) fn decoded_copies(
    on_disk: Option<ImageBytes>,
    committed: CommittedImage,
    svg: &SvgRenderer,
) -> Result<ReadCopies, UndecodedLength> {
    let decoded = |ImageBytes(bytes): ImageBytes| {
        let length = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        decoded_copy(bytes, svg).ok_or(UndecodedLength(length))
    };
    let on_disk = on_disk.map(decoded).transpose()?;
    let committed = match committed {
        CommittedImage::Absent => Some(None),
        CommittedImage::SameAsOnDisk => Some(on_disk.clone()),
        CommittedImage::Unreadable => None,
        CommittedImage::Bytes(bytes) => match decoded(bytes) {
            Err(undecoded) if on_disk.is_none() => return Err(undecoded),
            copy => Some(copy.ok()),
        },
    };
    Ok(ReadCopies { on_disk, committed })
}

fn decoded_copy(bytes: Vec<u8>, svg: &SvgRenderer) -> Option<ImageCopy> {
    let length = bytes.len();
    let image = Image::from_bytes(format_of(&bytes)?, bytes)
        .to_image_data(svg.clone())
        .ok()?;
    let size = image.size(0);
    let (width, height) = (
        u32::try_from(size.width.0).ok()?,
        u32::try_from(size.height.0).ok()?,
    );
    Some(ImageCopy {
        image: held_within_cap(image),
        width,
        height,
        size: size_caption(width, height, length),
    })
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

/// By the bytes, a file's name often giving another format.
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
    use super::*;

    fn copy(size: &str) -> ImageCopy {
        ImageCopy {
            image: Arc::new(RenderImage::new(Vec::new())),
            width: 160,
            height: 100,
            size: size.to_owned(),
        }
    }

    fn captions(copies: &ImageCopies) -> Vec<String> {
        let drawn = copies.drawn();
        drawn
            .into_iter()
            .map(|(copy, side)| copy.caption(side))
            .collect()
    }

    #[test]
    fn two_differing_copies_show_committed_before_and_disk_after() {
        let copies = ImageCopies {
            on_disk: Some(copy("new")),
            committed: Some(copy("old")),
        };

        assert_eq!(captions(&copies), ["Before: old", "After: new"]);
    }

    #[test]
    fn matching_copies_or_one_copy_show_once_unlabelled() {
        let same = Some(copy("same"));
        for (on_disk, committed, expected) in [
            (same.clone(), same, "same"),
            (Some(copy("new")), None, "new"),
            (None, Some(copy("old")), "old"),
        ] {
            assert_eq!(captions(&ImageCopies { on_disk, committed }), [expected]);
        }
        assert!(ImageCopies::default().drawn().is_empty());
    }

    #[test]
    fn a_size_is_captioned_in_pixels_and_bytes() {
        assert_eq!(size_caption(160, 100, 17_000), "160 × 100 pixels, 17 KB");
    }

    #[test]
    fn a_held_size_fits_the_longest_side_to_the_cap_and_never_scales_up() {
        assert_eq!(held_size(800, 600), (800, 600));
        assert_eq!(held_size(6_144, 4_096), (3_072, 2_048));
        assert_eq!(held_size(10, 40_000), (1, 3_072));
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

        let copy = decoded_copy(png(4_000, 10), &svg).unwrap();

        let held = copy.image.size(0);
        assert_eq!((held.width.0, held.height.0), (3_072, 8));
        assert_eq!((copy.width, copy.height), (4_000, 10));
    }
}
