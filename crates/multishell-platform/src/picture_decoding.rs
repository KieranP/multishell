//! A picture's bytes decoded by macOS, which reads far more formats than GPUI
//! does. See docs/design/files/image-tabs.md.

mod image_io;

use std::sync::{Mutex, PoisonError};

use objc2::rc::autoreleasepool;
use objc2_core_graphics::CGImage;

use image_io::{PictureSource, blue_first_pixels};

/// A cap on a picture's side holds the peak while decoding for one at a time.
static DECODING: Mutex<()> = Mutex::new(());

pub struct DecodedPicture {
    /// The file's own size, upright.
    pub width: u32,
    pub height: u32,
    /// The size of what is held, no larger than was asked.
    pub held_width: u32,
    pub held_height: u32,
    /// Blue, green, red and alpha a pixel in sRGB, as GPUI draws a picture.
    pub pixels: Vec<u8>,
}

/// The first picture in `bytes`, turned upright and scaled down to fit
/// `longest_side`; `None` for what macOS does not decode. Blocking.
pub fn decode_picture(bytes: Vec<u8>, longest_side: u32) -> Option<DecodedPicture> {
    let _one_at_a_time = DECODING.lock().unwrap_or_else(PoisonError::into_inner);
    autoreleasepool(|_| {
        let source = PictureSource::new(&bytes)?;
        // The source holds a copy, so two are never in memory while decoding.
        drop(bytes);
        let (width, height) = source.upright_size()?;
        let picture = source.picture(longest_side)?;
        drop(source);
        let mut pixels = blue_first_pixels(&picture)?;
        separate_alpha(&mut pixels);
        Some(DecodedPicture {
            width,
            height,
            held_width: u32::try_from(CGImage::width(Some(&picture))).ok()?,
            held_height: u32::try_from(CGImage::height(Some(&picture))).ok()?,
            pixels,
        })
    })
}

/// Core Graphics multiplies each colour by its alpha as it draws, which GPUI
/// does again.
fn separate_alpha(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        if alpha == 0 || alpha == 255 {
            continue;
        }
        for color in &mut pixel[..3] {
            let separated = (u32::from(*color) * 255 + alpha / 2) / alpha;
            *color = u8::try_from(separated).unwrap_or(u8::MAX);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use image::{ImageBuffer, ImageFormat, Rgba, RgbaImage};

    use super::*;

    const HEIC: &[u8] = include_bytes!("picture_decoding/samples/quarters.heic");
    const HEIC_ON_ITS_SIDE: &[u8] = include_bytes!("picture_decoding/samples/turned.heic");
    const JPEG_ON_ITS_SIDE: &[u8] = include_bytes!("picture_decoding/samples/turned.jpg");
    const ICNS: &[u8] = include_bytes!("picture_decoding/samples/quarters.icns");
    const AVIF: &[u8] = include_bytes!("picture_decoding/samples/quarters.avif");
    const JPEG_2000: &[u8] = include_bytes!("picture_decoding/samples/quarters.jp2");

    const DISPLAY_P3: &[u8] = include_bytes!("picture_decoding/samples/display-p3.png");
    const HIGH_RANGE: &[u8] = include_bytes!("picture_decoding/samples/high-range.exr");

    #[derive(Debug, PartialEq)]
    enum Color {
        Red,
        Green,
        Blue,
        Other,
    }

    fn decoded(bytes: &[u8], longest_side: u32) -> DecodedPicture {
        decode_picture(bytes.to_vec(), longest_side).unwrap()
    }

    fn sizes(picture: &DecodedPicture) -> [(u32, u32); 2] {
        [
            (picture.width, picture.height),
            (picture.held_width, picture.held_height),
        ]
    }

    fn color_at(picture: &DecodedPicture, x: u32, y: u32) -> Color {
        let start = ((y * picture.held_width + x) * 4) as usize;
        let [blue, green, red, alpha] = picture.pixels[start..start + 4] else {
            panic!("no pixel");
        };
        assert_eq!(alpha, 255);
        match (red > 200, green > 200, blue > 200) {
            (true, false, false) => Color::Red,
            (false, true, false) => Color::Green,
            (false, false, true) => Color::Blue,
            _ => Color::Other,
        }
    }

    fn encoded(picture: &RgbaImage, format: ImageFormat) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        picture.write_to(&mut bytes, format).unwrap();
        bytes.into_inner()
    }

    #[test]
    fn formats_gpui_does_not_read_are_decoded_with_their_colours_in_place() {
        for (name, bytes, (width, height)) in [
            ("heic", HEIC, (64, 32)),
            ("icns", ICNS, (32, 32)),
            ("avif", AVIF, (64, 32)),
            ("jp2", JPEG_2000, (64, 32)),
        ] {
            let picture = decoded(bytes, 100);

            assert_eq!(sizes(&picture), [(width, height); 2], "{name}");
            let corners = [
                color_at(&picture, 4, 4),
                color_at(&picture, 4, height - 5),
                color_at(&picture, width - 5, 4),
            ];
            assert_eq!(corners, [Color::Green, Color::Red, Color::Blue], "{name}");
        }
    }

    #[test]
    fn a_photo_taken_on_its_side_is_turned_upright() {
        for bytes in [HEIC_ON_ITS_SIDE, JPEG_ON_ITS_SIDE] {
            let picture = decoded(bytes, 100);

            assert_eq!(sizes(&picture), [(32, 64); 2]);
            let corners = [
                color_at(&picture, 4, 4),
                color_at(&picture, 27, 4),
                color_at(&picture, 4, 59),
            ];
            assert_eq!(corners, [Color::Red, Color::Green, Color::Blue]);
        }
    }

    #[test]
    fn a_picture_is_held_no_larger_than_asked_and_never_scaled_up() {
        let wide = encoded(&RgbaImage::new(400, 100), ImageFormat::Png);

        assert_eq!(sizes(&decoded(&wide, 200)), [(400, 100), (200, 50)]);
        assert_eq!(sizes(&decoded(&wide, 1_000)), [(400, 100); 2]);
    }

    #[test]
    fn a_see_through_colour_keeps_its_strength_and_its_alpha() {
        let orange = Rgba([200, 100, 0, 128]);
        let png = encoded(&RgbaImage::from_pixel(8, 8, orange), ImageFormat::Png);

        let picture = decoded(&png, 100);

        let [blue, green, red, alpha] = picture.pixels[..4] else {
            panic!("no pixel");
        };
        assert_eq!((blue, alpha), (0, 128));
        assert!(red.abs_diff(200) <= 1 && green.abs_diff(100) <= 1);
    }

    #[test]
    fn a_picture_of_sixteen_bits_a_channel_is_held_at_eight() {
        let deep = ImageBuffer::from_pixel(8, 4, Rgba([u16::MAX, 0, 0, u16::MAX]));
        let mut png = Cursor::new(Vec::new());
        deep.write_to(&mut png, ImageFormat::Png).unwrap();

        let picture = decoded(png.get_ref(), 100);

        assert_eq!(picture.pixels.len(), 8 * 4 * 4);
        assert_eq!(color_at(&picture, 0, 0), Color::Red);
    }

    #[test]
    fn a_wide_gamut_or_high_range_picture_is_held_in_the_srgb_colours_it_looks_like() {
        for (name, bytes, [red, green, blue]) in [
            ("16-bit display p3", DISPLAY_P3, [162u8, 99, 71]),
            ("linear exr", HIGH_RANGE, [188, 137, 0]),
        ] {
            let picture = decoded(bytes, 100);

            assert_eq!(picture.pixels.len(), 16 * 16 * 4, "{name}");
            let expected = [blue, green, red, 255];
            let is_near = |(held, expected): (&u8, u8)| held.abs_diff(expected) <= 2;
            let held = &picture.pixels[..4];
            assert!(held.iter().zip(expected).all(is_near), "{name}: {held:?}");
        }
    }

    #[test]
    fn bytes_that_are_no_picture_or_one_cut_short_give_none() {
        assert!(decode_picture(Vec::new(), 100).is_none());
        assert!(decode_picture(b"not a picture".to_vec(), 100).is_none());
        for cut in [HEIC.len() / 2, 40] {
            assert!(decode_picture(HEIC[..cut].to_vec(), 100).is_none(), "{cut}");
        }
    }
}
