use gpui::{App, Window};
use image::{Rgba, RgbaImage};
use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle};
use x11rb::connection::Connection;
use x11rb::errors::{ConnectError, ConnectionError, ReplyError};
use x11rb::protocol::xproto::{ConnectionExt, ImageFormat, ImageOrder, Setup};

use super::CapturedWindow;
use crate::Logger;

const BYTES_PER_PIXEL: usize = 4;

#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("reading the window handle: {0}")]
    Handle(#[from] HandleError),
    #[error("the window has no X11 handle, and X11 is the only Linux display read")]
    NotX11,
    #[error("connecting to the X server: {0}")]
    Connect(#[from] ConnectError),
    #[error("sending to the X server: {0}")]
    Connection(#[from] ConnectionError),
    #[error("reading the window from the X server: {0}")]
    Reply(#[from] ReplyError),
    #[error("the window's pixels are depth {depth}, not 8-bit true colour in 32 bits")]
    UnsupportedFormat { depth: u8 },
    #[error("the X server sent {received} bytes for a {width}x{height} window")]
    ShortImage {
        received: usize,
        width: u32,
        height: u32,
    },
}

/// X11 hands back only what a mapped window has presented.
pub const SHOWS_WINDOW_FOR_CAPTURE: bool = true;

/// Reads the window's pixels back from the X server, as the display shows them.
pub fn capture_window(window: &mut Window, _: &mut App) -> Result<CapturedWindow, CaptureError> {
    let RawWindowHandle::Xcb(handle) = HasWindowHandle::window_handle(window)?.as_raw() else {
        return Err(CaptureError::NotX11);
    };
    let x_window = handle.window.get();
    // GPUI keeps its connection private, so this opens a second one to the same display.
    let (connection, _) = x11rb::connect(None)?;
    let geometry = connection.get_geometry(x_window)?.reply()?;
    let image = connection
        .get_image(
            ImageFormat::Z_PIXMAP,
            x_window,
            0,
            0,
            geometry.width,
            geometry.height,
            u32::MAX,
        )?
        .reply()?;
    let layout = pixel_layout(connection.setup(), image.depth, image.visual)
        .ok_or(CaptureError::UnsupportedFormat { depth: image.depth })?;
    let image = rgba_from_pixels(
        &image.data,
        u32::from(geometry.width),
        u32::from(geometry.height),
        &layout,
    )?;
    Ok(CapturedWindow::new(image, window))
}

/// Runs `capture` once the window has presented a frame to the X server.
pub fn when_capturable(
    window: &mut Window,
    _: Logger,
    _: &mut App,
    capture: impl FnOnce(&mut Window, &mut App) + 'static,
) {
    // Next-frame callbacks run before that frame draws, so the second one follows a present.
    window.on_next_frame(move |window, _| window.on_next_frame(capture));
}

/// Where a 32-bit pixel keeps each 8-bit colour.
struct PixelLayout {
    red_mask: u32,
    green_mask: u32,
    blue_mask: u32,
    is_most_significant_byte_first: bool,
}

fn pixel_layout(setup: &Setup, depth: u8, visual_id: u32) -> Option<PixelLayout> {
    let is_32_bits = setup
        .pixmap_formats
        .iter()
        .any(|format| format.depth == depth && format.bits_per_pixel == 32);
    let visual = setup
        .roots
        .iter()
        .flat_map(|screen| &screen.allowed_depths)
        .flat_map(|allowed| &allowed.visuals)
        .find(|visual| visual.visual_id == visual_id)?;
    let masks = [visual.red_mask, visual.green_mask, visual.blue_mask];
    let is_8_bit_color = masks.iter().all(|mask| mask.count_ones() == 8);
    (is_32_bits && is_8_bit_color).then(|| PixelLayout {
        red_mask: visual.red_mask,
        green_mask: visual.green_mask,
        blue_mask: visual.blue_mask,
        is_most_significant_byte_first: setup.image_byte_order == ImageOrder::MSB_FIRST,
    })
}

fn rgba_from_pixels(
    data: &[u8],
    width: u32,
    height: u32,
    layout: &PixelLayout,
) -> Result<RgbaImage, CaptureError> {
    let pixel_count = width as usize * height as usize;
    let short_image = || CaptureError::ShortImage {
        received: data.len(),
        width,
        height,
    };
    let (pixels, _) = data
        .get(..pixel_count * BYTES_PER_PIXEL)
        .ok_or_else(short_image)?
        .as_chunks::<BYTES_PER_PIXEL>();
    let channel = |pixel: u32, mask: u32| ((pixel & mask) >> mask.trailing_zeros()) as u8;
    let mut rgba = RgbaImage::new(width, height);
    for (target, &bytes) in rgba.pixels_mut().zip(pixels) {
        let pixel = if layout.is_most_significant_byte_first {
            u32::from_be_bytes(bytes)
        } else {
            u32::from_le_bytes(bytes)
        };
        // The window is opaque on screen, whatever a 32-bit visual's top byte holds.
        *target = Rgba([
            channel(pixel, layout.red_mask),
            channel(pixel, layout.green_mask),
            channel(pixel, layout.blue_mask),
            u8::MAX,
        ]);
    }
    Ok(rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LITTLE_ENDIAN_XRGB: PixelLayout = PixelLayout {
        red_mask: 0x00ff_0000,
        green_mask: 0x0000_ff00,
        blue_mask: 0x0000_00ff,
        is_most_significant_byte_first: false,
    };

    #[test]
    fn a_little_endian_xrgb_pixel_reads_back_as_its_opaque_colour() {
        let blue_green_red_unused = [0x30, 0x20, 0x10, 0x00];
        let image = rgba_from_pixels(&blue_green_red_unused, 1, 1, &LITTLE_ENDIAN_XRGB)
            .expect("one whole pixel");
        assert_eq!(image.get_pixel(0, 0), &Rgba([0x10, 0x20, 0x30, 0xff]));
    }

    #[test]
    fn a_big_endian_xrgb_pixel_reads_back_as_its_opaque_colour() {
        let layout = PixelLayout {
            is_most_significant_byte_first: true,
            ..LITTLE_ENDIAN_XRGB
        };
        let unused_red_green_blue = [0x00, 0x10, 0x20, 0x30];
        let image =
            rgba_from_pixels(&unused_red_green_blue, 1, 1, &layout).expect("one whole pixel");
        assert_eq!(image.get_pixel(0, 0), &Rgba([0x10, 0x20, 0x30, 0xff]));
    }

    #[test]
    fn an_image_shorter_than_the_window_is_refused() {
        let one_pixel = [0; BYTES_PER_PIXEL];
        let result = rgba_from_pixels(&one_pixel, 2, 1, &LITTLE_ENDIAN_XRGB);
        assert!(matches!(
            result,
            Err(CaptureError::ShortImage { received: 4, .. })
        ));
    }
}
