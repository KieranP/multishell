use std::borrow::Cow;
use std::time::Duration;

use gpui::{App, Window};
use image::RgbaImage;
use image::imageops::{FilterType, resize};

use super::pixel_rectangle;
use crate::app::log_error;
use crate::platform::web_page::{picture_pages, take_page_pictures};

/// The window stays off screen for a shot: Metal draws it offscreen anyway.
pub(crate) const SHOWS_WINDOW_FOR_SHOT: bool = false;
/// After it a shot goes without the pages drawn in its window.
const PICTURE_PATIENCE: Duration = Duration::from_secs(2);

/// Metal's failure to draw the frame offscreen, as GPUI words it.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub(crate) struct CaptureError(String);

/// Draws the window afresh and reads the frame back from an offscreen texture.
pub(super) fn capture_window(window: &mut Window, cx: &mut App) -> Result<RgbaImage, CaptureError> {
    // macOS sends no frames to a hidden or covered window, so draw here instead of waiting.
    window.refresh();
    window.draw(cx).clear(cx);
    let mut shot = window
        .render_to_image()
        .map_err(|error| CaptureError(format!("{error:#}")))?;
    let scale = shot.width() as f32 / f32::from(window.viewport_size().width);
    for (bounds, picture) in take_page_pictures(window, cx) {
        let place = pixel_rectangle(bounds, scale, shot.dimensions());
        draw_under(&mut shot, &picture, place);
    }
    Ok(shot)
}

/// GPUI leaves a page's place clear, with what it draws over the page premultiplied there.
fn draw_under(
    shot: &mut RgbaImage,
    picture: &RgbaImage,
    (x, y, width, height): (u32, u32, u32, u32),
) {
    if width == 0 || height == 0 {
        return;
    }
    let picture = if picture.dimensions() == (width, height) {
        Cow::Borrowed(picture)
    } else {
        Cow::Owned(resize(picture, width, height, FilterType::Triangle))
    };
    for (across, down, under) in picture.enumerate_pixels() {
        let Some(over) = shot.get_pixel_mut_checked(x + across, y + down) else {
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
pub(crate) fn when_capturable(
    window: &Window,
    cx: &mut App,
    capture: impl FnOnce(&mut Window, &mut App) + 'static,
) {
    let Some(picturing) = picture_pages(window, cx) else {
        return window.defer(cx, capture);
    };
    window
        .spawn(cx, async move |cx| {
            let patience = cx.background_executor().timer(PICTURE_PATIENCE);
            tokio::select! {
                () = picturing => {}
                () = patience => log_error("taking a shot's page", &"WebKit gave no picture in time"),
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
    fn a_page_shows_where_the_shot_is_clear_and_through_what_is_half_drawn_over_it() {
        let drawn = Rgba([10, 20, 30, 255]);
        let mut shot = RgbaImage::from_pixel(4, 2, drawn);
        shot.put_pixel(1, 1, Rgba([0, 0, 0, 0]));
        shot.put_pixel(2, 1, Rgba([100, 0, 0, 127]));
        let page = RgbaImage::from_pixel(6, 2, Rgba([0, 200, 0, 255]));

        draw_under(&mut shot, &page, (1, 1, 3, 1));

        assert_eq!(*shot.get_pixel(1, 1), Rgba([0, 200, 0, 255]));
        assert_eq!(*shot.get_pixel(2, 1), Rgba([100, 100, 0, 255]));
        assert_eq!(*shot.get_pixel(3, 1), drawn);
        assert_eq!(*shot.get_pixel(1, 0), drawn);
    }
}
