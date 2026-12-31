//! A copied TIFF as a PNG of the same colours. `image` reads the pixels, but neither half floats
//! nor whether the colours are already multiplied by the alpha, as AppKit writes them.

use std::error::Error;
use std::io::Cursor;

use image::codecs::png::PngEncoder;
use image::{DynamicImage, ImageEncoder, ImageFormat, Rgb32FImage, Rgba32FImage};
use tiff::ColorType;
use tiff::decoder::{Decoder, DecodingResult};
use tiff::tags::{ExtraSamples, SampleFormat, Tag};

type TiffDecoder<'a> = Decoder<Cursor<&'a [u8]>>;

pub(super) fn png_of_tiff(tiff: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut decoder = Decoder::new(Cursor::new(tiff))?;
    let color_profile = decoder.find_tag(Tag::IccProfile)?;
    let mut pixels = match half_float_pixels(&mut decoder)? {
        Some(pixels) => pixels,
        None => image::load_from_memory_with_format(tiff, ImageFormat::Tiff)?,
    };
    if has_multiplied_colors(&mut decoder)? {
        pixels = divided_by_alpha(pixels);
    }
    // A PNG holds no floats.
    pixels = match pixels {
        DynamicImage::ImageRgb32F(_) => DynamicImage::ImageRgb16(pixels.into_rgb16()),
        DynamicImage::ImageRgba32F(_) => DynamicImage::ImageRgba16(pixels.into_rgba16()),
        whole_numbers => whole_numbers,
    };
    let mut png = Vec::new();
    let mut encoder = PngEncoder::new(&mut png);
    if let Some(profile) = color_profile {
        encoder.set_icc_profile(profile.into_u8_vec()?)?;
    }
    pixels.write_with_encoder(encoder)?;
    Ok(png)
}

fn has_multiplied_colors(decoder: &mut TiffDecoder) -> Result<bool, Box<dyn Error>> {
    let extra = decoder.find_tag_unsigned_vec::<u16>(Tag::ExtraSamples)?;
    let multiplied = ExtraSamples::AssociatedAlpha.to_u16();
    Ok(extra.is_some_and(|it| it.first() == Some(&multiplied)))
}

/// `None` where the samples are of another kind.
fn half_float_pixels(decoder: &mut TiffDecoder) -> Result<Option<DynamicImage>, Box<dyn Error>> {
    let colors = decoder.colortype()?;
    let format = decoder.find_tag_unsigned_vec::<u16>(Tag::SampleFormat)?;
    let is_float = format.is_some_and(|it| it.first() == Some(&SampleFormat::IEEEFP.to_u16()));
    if !is_float || !matches!(colors, ColorType::RGB(16) | ColorType::RGBA(16)) {
        return Ok(None);
    }
    let DecodingResult::F16(samples) = decoder.read_image()? else {
        return Ok(None);
    };
    let (width, height) = decoder.dimensions()?;
    let samples = samples.into_iter().map(|it| it.to_f32()).collect();
    let pixels = match colors {
        ColorType::RGBA(_) => {
            Rgba32FImage::from_raw(width, height, samples).map(DynamicImage::ImageRgba32F)
        }
        _ => Rgb32FImage::from_raw(width, height, samples).map(DynamicImage::ImageRgb32F),
    };
    Ok(Some(pixels.ok_or("fewer samples than its size calls for")?))
}

/// A picture of eight bits a channel stays one.
fn divided_by_alpha(pixels: DynamicImage) -> DynamicImage {
    if let DynamicImage::ImageRgba8(mut pixels) = pixels {
        for pixel in pixels.pixels_mut() {
            let [colors @ .., alpha] = &mut pixel.0;
            for color in colors {
                let whole = f32::from(*color) * 255.0 / f32::from((*alpha).max(1));
                *color = whole.round().min(255.0) as u8;
            }
        }
        return DynamicImage::ImageRgba8(pixels);
    }
    let mut pixels = pixels.into_rgba32f();
    for pixel in pixels.pixels_mut() {
        let [colors @ .., alpha] = &mut pixel.0;
        for color in colors.iter_mut().filter(|_| *alpha > 0.0) {
            *color /= *alpha;
        }
    }
    DynamicImage::ImageRgba32F(pixels)
}
