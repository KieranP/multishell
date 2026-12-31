//! A window's pixels as the display shows them.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

use gpui::{App, Bounds, Global, Pixels, Window};
use image::RgbaImage;
use image::imageops::crop_imm;
use image::math::Rect;

#[cfg(target_os = "linux")]
pub use linux::{CaptureError, SHOWS_WINDOW_FOR_CAPTURE, capture_window, when_capturable};
#[cfg(target_os = "macos")]
pub use macos::{CaptureError, SHOWS_WINDOW_FOR_CAPTURE, capture_window, when_capturable};

struct CapturingWindow;

impl Global for CapturingWindow {}

/// Whether a window is being drawn to be captured, which has nothing but GPUI's own drawing.
pub fn is_capturing_window(cx: &App) -> bool {
    cx.has_global::<CapturingWindow>()
}

pub struct CapturedWindow {
    pub image: RgbaImage,
    pixels_per_point: f32,
}

impl CapturedWindow {
    fn new(image: RgbaImage, window: &Window) -> CapturedWindow {
        let pixels_per_point = image.width() as f32 / f32::from(window.viewport_size().width);
        CapturedWindow {
            image,
            pixels_per_point,
        }
    }

    /// The part of it `within` covers.
    pub fn cropped_to(&self, within: Bounds<Pixels>) -> RgbaImage {
        let part = self.pixel_rectangle(within);
        crop_imm(&self.image, part.x, part.y, part.width, part.height).to_image()
    }

    /// `within` in device pixels, kept inside the image.
    fn pixel_rectangle(&self, within: Bounds<Pixels>) -> Rect {
        let pixels = |points: Pixels| {
            let pixels = f32::from(points) * self.pixels_per_point;
            pixels.round().max(0.0) as u32
        };
        let (image_width, image_height) = self.image.dimensions();
        let x = pixels(within.origin.x).min(image_width);
        let y = pixels(within.origin.y).min(image_height);
        Rect {
            x,
            y,
            width: pixels(within.size.width).min(image_width - x),
            height: pixels(within.size.height).min(image_height - y),
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::{point, px, size};

    use super::*;

    fn captured(width: u32, height: u32) -> CapturedWindow {
        CapturedWindow {
            image: RgbaImage::from_fn(width, height, |x, y| image::Rgba([x as u8, y as u8, 0, 0])),
            pixels_per_point: 2.0,
        }
    }

    #[test]
    fn a_pane_is_cut_out_in_device_pixels_and_kept_inside_the_image() {
        let pane = Bounds::new(point(px(10.0), px(20.0)), size(px(100.0), px(50.0)));

        let whole = captured(250, 150).cropped_to(pane);
        assert_eq!(whole.dimensions(), (200, 100));
        assert_eq!(whole.get_pixel(0, 0).0, [20, 40, 0, 0]);

        assert_eq!(captured(100, 60).cropped_to(pane).dimensions(), (80, 20));
    }
}
