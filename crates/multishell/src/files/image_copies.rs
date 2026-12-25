//! An image tab's copies: the file on disk and its committed copy, decoded
//! off the main thread. See docs/design/files/image-tabs.md.

mod picture;

use std::sync::Arc;

use gpui::{RenderImage, SvgRenderer};
use multishell_core::shared::hex_digest::sha256_hex;
use multishell_daemon::{CommittedImage, ImageBytes};

use super::byte_size::byte_size;
use crate::words::t;
use picture::{Picture, decoded_picture};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum ImageSide {
    Before,
    After,
}

/// One decoded copy and the size its caption gives.
#[derive(Clone)]
pub(super) struct ImageCopy {
    pub(crate) image: Arc<RenderImage>,
    pub(crate) width: u32,
    pub(crate) height: u32,
    size: String,
    /// Of the file's bytes, to know them again in another read.
    digest: Arc<str>,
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
pub(super) struct ImageCopies {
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
pub(super) struct ReadCopies {
    on_disk: Option<ImageCopy>,
    /// `None` where git could not read it.
    committed: Option<Option<ImageCopy>>,
}

impl ReadCopies {
    pub(super) fn is_committed_copy_unread(&self) -> bool {
        self.committed.is_none()
    }

    /// The copies to draw, the committed one of `last` standing in for one git
    /// could not read; `None` where that leaves nothing the read can vouch for.
    pub(crate) fn after(self, last: Option<&ImageCopies>) -> Option<ImageCopies> {
        let committed = match self.committed {
            Some(committed) => committed,
            None => {
                let kept = last?.committed.clone();
                let on_disk = self.on_disk.as_ref();
                // One picture of the two, as `drawn` tells copies apart by theirs.
                match (&kept, on_disk) {
                    (Some(kept), Some(on_disk)) if kept.digest == on_disk.digest => {
                        Some(on_disk.clone())
                    }
                    _ => kept,
                }
            }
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
pub(super) struct UndecodedLength(pub(crate) u64);

/// The copies decoded. A committed copy that is no image is left out beside a
/// file that is one. Blocking.
pub(super) fn decoded_copies(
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
    let digest = sha256_hex(&bytes).into();
    let Picture {
        held,
        width,
        height,
    } = decoded_picture(bytes, svg)?;
    Some(ImageCopy {
        image: held,
        width,
        height,
        size: size_caption(width, height, length),
        digest,
    })
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in crate::files) fn undrawn_picture(width: u32, height: u32) -> ImageCopies {
        ImageCopies {
            on_disk: Some(ImageCopy {
                width,
                height,
                ..copy("picture")
            }),
            committed: None,
        }
    }

    fn copy(size: &str) -> ImageCopy {
        ImageCopy {
            image: Arc::new(RenderImage::new(Vec::new())),
            width: 160,
            height: 100,
            size: size.to_owned(),
            digest: size.into(),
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

    pub(in crate::files) fn encoded(
        width: u32,
        height: u32,
        format: image::ImageFormat,
    ) -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(width, height)
            .write_to(&mut bytes, format)
            .unwrap();
        bytes.into_inner()
    }

    #[gpui::test]
    fn an_image_as_committed_is_drawn_once_when_git_fails_on_its_next_read(
        cx: &mut gpui::TestAppContext,
    ) {
        let svg = cx.update(|cx| cx.svg_renderer());
        let read = |width, committed| {
            let bytes = encoded(width, 10, image::ImageFormat::Png);
            decoded_copies(Some(ImageBytes(bytes)), committed, &svg).unwrap()
        };
        let drawn_sides = |copies: &ImageCopies| -> Vec<Option<ImageSide>> {
            copies.drawn().into_iter().map(|(_, side)| side).collect()
        };
        let first = read(20, CommittedImage::SameAsOnDisk).after(None).unwrap();
        assert_eq!(drawn_sides(&first), [None]);

        let again = read(20, CommittedImage::Unreadable).after(Some(&first));
        let edited = read(30, CommittedImage::Unreadable).after(Some(&first));

        assert_eq!(drawn_sides(&again.unwrap()), [None]);
        assert_eq!(
            drawn_sides(&edited.unwrap()),
            [Some(ImageSide::Before), Some(ImageSide::After)]
        );
    }

    #[cfg(target_os = "macos")]
    #[gpui::test]
    fn a_format_only_macos_reads_and_a_wide_gamuts_colours_are_drawn_on_a_mac(
        cx: &mut gpui::TestAppContext,
    ) {
        const HEIC: &[u8] = include_bytes!(
            "../../../multishell-platform/src/picture_decoding/samples/quarters.heic"
        );
        const DISPLAY_P3: &[u8] = include_bytes!(
            "../../../multishell-platform/src/picture_decoding/samples/display-p3.png"
        );
        let svg = cx.update(|cx| cx.svg_renderer());

        for (file, (width, height), blue_first) in [
            (HEIC, (64, 32), [0, 255, 0, 255]),
            (DISPLAY_P3, (16, 16), [71, 99, 162, 255]),
        ] {
            let copy = decoded_copy(file.to_vec(), &svg).unwrap();

            assert_eq!(copy.caption(None), size_caption(width, height, file.len()));
            let drawn = &copy.image.as_bytes(0).unwrap()[..4];
            let is_near = |(drawn, expected): (&u8, u8)| drawn.abs_diff(expected) <= 2;
            assert!(drawn.iter().zip(blue_first).all(is_near), "{drawn:?}");
        }
    }

    #[gpui::test]
    fn a_copy_past_the_decode_cap_is_held_at_the_cap_and_captioned_at_its_own_size(
        cx: &mut gpui::TestAppContext,
    ) {
        let svg = cx.update(|cx| cx.svg_renderer());

        let copy = decoded_copy(encoded(4_000, 10, image::ImageFormat::Png), &svg).unwrap();

        let held = copy.image.size(0);
        assert_eq!((held.width.0, held.height.0), (3_072, 8));
        assert_eq!((copy.width, copy.height), (4_000, 10));
    }
}
