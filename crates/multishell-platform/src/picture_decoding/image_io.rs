//! ImageIO's reading of a picture in any format macOS knows, and Core Graphics' redrawing of one
//! into the pixels a window takes. docs/develop/unsafe-code.md lists the safe ways tried.
#![expect(unsafe_code, reason = "nothing checks what ImageIO's options hold")]

use std::ptr;

use objc2_core_foundation::{
    CFBoolean, CFData, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect,
    CGSize,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGColorSpace, CGContext, CGDataProvider,
    CGImage, CGImageAlphaInfo, CGImageByteOrderInfo,
};
use objc2_image_io::CGImageSource;

/// Each of these constants holds this text, and reading one is `unsafe`.
const PIXEL_WIDTH: &str = "PixelWidth";
const PIXEL_HEIGHT: &str = "PixelHeight";
const ORIENTATION: &str = "Orientation";
const FROM_WHOLE_PICTURE: &str = "kCGImageSourceCreateThumbnailFromImageAlways";
const TURNED_UPRIGHT: &str = "kCGImageSourceCreateThumbnailWithTransform";
const DECODED_AT_ONCE: &str = "kCGImageSourceShouldCacheImmediately";
const LONGEST_SIDE: &str = "kCGImageSourceThumbnailMaxPixelSize";
const SRGB: &str = "kCGColorSpaceSRGB";

const BITS_A_CHANNEL: usize = 8;
const BYTES_A_PIXEL: usize = 4;

/// EXIF's orientations that turn a picture on its side.
const ON_ITS_SIDE: std::ops::RangeInclusive<i64> = 5..=8;

/// A picture's bytes, as ImageIO reads them. A file of several is read at its first.
pub(super) struct PictureSource(CFRetained<CGImageSource>);

impl PictureSource {
    pub(super) fn new(bytes: &[u8]) -> Option<PictureSource> {
        let data = CFData::from_bytes(bytes);
        // SAFETY: with no options there is nothing of a wrong type to hand over,
        // and the source keeps the data.
        unsafe { CGImageSource::with_data(&data, None) }.map(PictureSource)
    }

    /// Width and height by the header, once upright.
    pub(super) fn upright_size(&self) -> Option<(u32, u32)> {
        // SAFETY: no options, and an index with no picture is answered with none.
        let properties = unsafe { self.0.properties_at_index(0, None) }?;
        // SAFETY: ImageIO's keys are all strings, and a value is read as no more
        // than an object until its type is checked.
        let properties = unsafe { properties.cast_unchecked::<CFString, CFType>() };
        let number = |name| {
            let value = properties.get(&CFString::from_static_str(name))?;
            value.downcast_ref::<CFNumber>()?.as_i64()
        };
        let side = |name| u32::try_from(number(name)?).ok().filter(|side| *side > 0);
        let (width, height) = (side(PIXEL_WIDTH)?, side(PIXEL_HEIGHT)?);
        let is_on_its_side = number(ORIENTATION).is_some_and(|it| ON_ITS_SIDE.contains(&it));
        Some(match is_on_its_side {
            true => (height, width),
            false => (width, height),
        })
    }

    /// The picture upright, scaled down to `longest_side` where it is larger.
    pub(super) fn picture(&self, longest_side: u32) -> Option<CFRetained<CGImage>> {
        let names = [
            FROM_WHOLE_PICTURE,
            TURNED_UPRIGHT,
            DECODED_AT_ONCE,
            LONGEST_SIDE,
        ]
        .map(CFString::from_static_str);
        let is_so = CFBoolean::new(true);
        let longest_side = CFNumber::new_i64(i64::from(longest_side));
        let options = CFDictionary::<CFString, CFType>::from_slices(
            &names.each_ref().map(|name| &**name),
            &[is_so, is_so, is_so, &longest_side],
        );
        // SAFETY: each key is ImageIO's own and holds the boolean or number it
        // asks for; an index with no picture is answered with none.
        unsafe { self.0.thumbnail_at_index(0, Some(options.as_opaque())) }
    }
}

/// `picture`'s pixels in sRGB, each blue, green, red and alpha, colours
/// multiplied by the alpha, rows from the top with nothing between them.
pub(super) fn blue_first_pixels(picture: &CGImage) -> Option<Vec<u8>> {
    let (width, height) = (
        CGImage::width(Some(picture)),
        CGImage::height(Some(picture)),
    );
    let bytes_a_row = width.checked_mul(BYTES_A_PIXEL)?;
    let length = bytes_a_row.checked_mul(height).filter(|it| *it > 0)?;
    let space = CGColorSpace::with_name(Some(&CFString::from_static_str(SRGB)))?;
    let layout = CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0;
    // SAFETY: handed no buffer, Core Graphics makes and frees its own, and
    // answers none for a size or layout it does not take.
    let canvas = unsafe {
        CGBitmapContextCreate(
            ptr::null_mut(),
            width,
            height,
            BITS_A_CHANNEL,
            bytes_a_row,
            Some(&space),
            layout,
        )
    }?;
    let whole = CGRect::new(CGPoint::ZERO, CGSize::new(width as f64, height as f64));
    CGContext::draw_image(Some(&canvas), whole, Some(picture));
    let drawn = CGBitmapContextCreateImage(Some(&canvas))?;
    let pixels = CGDataProvider::data(CGImage::data_provider(Some(&drawn)).as_deref())?;
    let is_as_asked = CGImage::bytes_per_row(Some(&drawn)) == bytes_a_row;
    (is_as_asked && pixels.len() == length).then(|| pixels.to_vec())
}
