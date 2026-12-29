use std::borrow::Cow;
use std::time::Duration;

use gpui::{App, Window};
use image::RgbaImage;
use image::imageops::{FilterType, resize};
use image::math::Rect;

use super::{CapturedWindow, CapturingWindow};
use crate::Logger;
use crate::native_window::show_frame;
use crate::web_page::{picture_pages, take_page_pictures};

/// The window stays off screen for a capture: Metal draws it offscreen anyway.
pub const SHOWS_WINDOW_FOR_CAPTURE: bool = false;
/// After it a capture goes without the pages drawn in its window.
const PICTURE_PATIENCE: Duration = Duration::from_secs(2);

/// Metal's failure to draw the frame offscreen, as GPUI words it.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct CaptureError(String);

/// Draws the window afresh and reads the frame back from an offscreen texture.
pub fn capture_window(window: &mut Window, cx: &mut App) -> Result<CapturedWindow, CaptureError> {
    // macOS sends no frames to a hidden or covered window, so draw here instead of waiting.
    window.refresh();
    cx.set_global(CapturingWindow);
    window.draw(cx).clear(cx);
    cx.remove_global::<CapturingWindow>();
    let image = window
        .render_to_image()
        .map_err(|error| CaptureError(format!("{error:#}")))?;
    let mut captured = CapturedWindow::new(image, window);
    for (bounds, picture) in take_page_pictures(window, cx) {
        let place = captured.pixel_rectangle(bounds);
        draw_under(&mut captured.image, &picture, place);
    }
    Ok(captured)
}

/// GPUI leaves a page's place clear, with what it draws over the page premultiplied there.
fn draw_under(captured: &mut RgbaImage, picture: &RgbaImage, place: Rect) {
    let Rect {
        x,
        y,
        width,
        height,
    } = place;
    if width == 0 || height == 0 {
        return;
    }
    let picture = if picture.dimensions() == (width, height) {
        Cow::Borrowed(picture)
    } else {
        Cow::Owned(resize(picture, width, height, FilterType::Triangle))
    };
    for (across, down, under) in picture.enumerate_pixels() {
        let Some(over) = captured.get_pixel_mut_checked(x + across, y + down) else {
            continue;
        };
        let [red, green, blue, opacity] = &mut over.0;
        let shows_through = u16::from(u8::MAX - *opacity);
        for (over, under) in [red, green, blue].into_iter().zip(under.0) {
            let seen = u16::from(under) * shows_through / u16::from(u8::MAX);
            *over = over.saturating_add(u8::try_from(seen).unwrap_or(u8::MAX));
        }
        *opacity = u8::MAX;
    }
}

/// Runs `capture` once the window is built, and the pages in it pictured; it draws its own frame.
/// GPUI makes and places a page only as it shows a frame, so one comes before the pictures.
pub fn when_capturable(
    window: &mut Window,
    log: Logger,
    cx: &mut App,
    capture: impl FnOnce(&mut Window, &mut App) + 'static,
) {
    let showing = show_frame(window, cx);
    window
        .spawn(cx, async move |cx| {
            showing.await;
            let picturing = cx.update(|window, cx| picture_pages(window, cx));
            if let Ok(Some(picturing)) = picturing {
                let patience = cx.background_executor().timer(PICTURE_PATIENCE);
                tokio::select! {
                    () = picturing => {}
                    () = patience => log("capturing a page of the window", &"WebKit gave no picture in time"),
                }
            }
            let _window_closed = cx.update(capture);
        })
        .detach();
}

#[cfg(test)]
mod tests {
    use image::Rgba;

    use super::*;

    #[test]
    fn a_page_shows_where_the_capture_is_clear_and_through_what_is_half_drawn_over_it() {
        let drawn = Rgba([10, 20, 30, 255]);
        let mut captured = RgbaImage::from_pixel(4, 2, drawn);
        captured.put_pixel(1, 1, Rgba([0, 0, 0, 0]));
        captured.put_pixel(2, 1, Rgba([100, 0, 0, 127]));
        let page = RgbaImage::from_pixel(6, 2, Rgba([0, 200, 0, 255]));

        let place = Rect {
            x: 1,
            y: 1,
            width: 3,
            height: 1,
        };
        draw_under(&mut captured, &page, place);

        assert_eq!(*captured.get_pixel(1, 1), Rgba([0, 200, 0, 255]));
        assert_eq!(*captured.get_pixel(2, 1), Rgba([100, 100, 0, 255]));
        assert_eq!(*captured.get_pixel(3, 1), drawn);
        assert_eq!(*captured.get_pixel(1, 0), drawn);
    }
}
