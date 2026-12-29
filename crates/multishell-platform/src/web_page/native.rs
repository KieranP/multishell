//! WebKit's view handed to GPUI, which places, hides and layers it.
//! docs/develop/unsafe-code.md lists the safe ways tried.
#![expect(unsafe_code, reason = "GPUI cannot check the view it is handed")]

use std::ops::Range;
use std::ptr::NonNull;
use std::rc::Rc;

use gpui::{App, FocusHandle, Focusable, Hsla, IntoElement, NativeView, Rgba, Window};
use multishell_webview::{ImageRequest, PageEvent, PageView};

use super::picture::{PageDrawn, PagePlace, PictureAsk};
use crate::Logger;

pub struct WebPage {
    // Dropped first, so the page has stopped by the time it leaves the window.
    view: Rc<PageView>,
    in_window: NativeView,
    place: Rc<PagePlace>,
}

impl WebPage {
    /// `None` where the window can hold no view of WebKit's.
    pub fn new(
        page_path: &str,
        on_event: impl Fn(PageEvent) + 'static,
        on_image_request: impl Fn(ImageRequest) + 'static,
        log: Logger,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<WebPage> {
        let drawn = PageDrawn::not_yet();
        let on_event = drawn.hearing(on_event);
        let view = Rc::new(PageView::new(page_path, on_event, on_image_request)?);
        let pointer = NonNull::from(view.as_view()).cast();
        // SAFETY: it is a live `NSView` just made, so in no window, and GPUI takes its own hold
        // on it. Nothing here moves, hides or resizes it.
        let in_window = unsafe { NativeView::new(pointer, window, cx) };
        match in_window {
            Ok(in_window) => {
                let pictured = Rc::downgrade(&view);
                let on_picture_ask = move |ask: PictureAsk| {
                    let Some(view) = pictured.upgrade() else {
                        return;
                    };
                    view.take_picture(|picture| {
                        if let Some(picture) = picture {
                            let _capture_gone = ask.send(picture);
                        }
                    });
                };
                let place = PagePlace::new(window, drawn, on_picture_ask, log, cx);
                Some(WebPage {
                    view,
                    in_window,
                    place,
                })
            }
            Err(error) => {
                log("showing a page in the window", &*error);
                None
            }
        }
    }

    pub fn load(&self, html: &str) {
        self.view.load(html);
    }

    pub fn scroll_to(&self, offset: f64) {
        self.view.scroll_to(offset);
    }

    pub fn paint_find(&self, matches: &[Range<usize>], selected: Option<usize>, reveals: bool) {
        self.view.paint_find(matches, selected, reveals);
    }

    pub fn copy_selection(&self) {
        self.view.copy_selection();
    }

    pub fn select_all(&self) {
        self.view.select_all();
    }

    /// Behind the page, where it has yet to draw or a scroll overshoots.
    pub fn set_background(&self, color: Hsla, cx: &mut App) {
        let Rgba { r, g, b, a } = color.into();
        self.view.set_background([r, g, b, a]);
        self.in_window.set_background(color, cx);
    }

    /// What the keyboard is given to for the page to have it, as a click on the page does.
    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.in_window.focus_handle(cx)
    }

    pub fn element(&self) -> impl IntoElement + use<> {
        self.place.around(self.in_window.clone())
    }
}
