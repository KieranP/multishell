//! Pictures of the pages in a window, for a shot of it: GPUI's own capture leaves their places
//! clear. Docs/design/files/rendered-tabs.md.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use gpui::{
    AnyWindowHandle, App, Bounds, Div, Global, IntoElement, ParentElement, Pixels, Styled, Window,
    canvas, div,
};
use image::RgbaImage;
use tokio::sync::oneshot;

use crate::app::log_error;

/// Answers with the bytes of an image, or is dropped where there is none.
pub(super) type PictureAsk = oneshot::Sender<Vec<u8>>;

/// Where a page was last drawn, and its picture once one is asked for.
pub(super) struct PagePlace {
    window: AnyWindowHandle,
    bounds: Cell<Bounds<Pixels>>,
    asks: Box<dyn Fn(PictureAsk)>,
    picture: RefCell<Option<RgbaImage>>,
}

#[derive(Default)]
struct PagePlaces(Vec<Weak<PagePlace>>);

impl Global for PagePlaces {}

impl PagePlace {
    pub(super) fn new(
        window: &Window,
        asks: impl Fn(PictureAsk) + 'static,
        cx: &mut App,
    ) -> Rc<PagePlace> {
        let place = Rc::new(PagePlace {
            window: window.window_handle(),
            bounds: Cell::default(),
            asks: Box::new(asks),
            picture: RefCell::default(),
        });
        let places = &mut cx.default_global::<PagePlaces>().0;
        places.retain(|place| place.strong_count() > 0);
        places.push(Rc::downgrade(&place));
        place
    }

    /// `page`, filling what it is in, with its place noted as it is drawn.
    pub(super) fn around(self: &Rc<Self>, page: impl IntoElement) -> Div {
        let place = self.clone();
        let notes_bounds = canvas(
            move |bounds, _, _| place.bounds.set(bounds),
            |_, (), _, _| (),
        );
        div()
            .relative()
            .size_full()
            .child(page)
            .child(notes_bounds.absolute().size_full())
    }

    async fn read_picture(self: Rc<Self>, came: oneshot::Receiver<Vec<u8>>) {
        let Ok(bytes) = came.await else {
            return;
        };
        match image::load_from_memory(&bytes) {
            Ok(picture) => {
                self.picture.replace(Some(picture.into_rgba8()));
            }
            Err(error) => log_error("reading a page's picture", &error),
        }
    }
}

fn places_in(window: &Window, cx: &App) -> Vec<Rc<PagePlace>> {
    let Some(places) = cx.try_global::<PagePlaces>() else {
        return Vec::new();
    };
    let live = places.0.iter().filter_map(Weak::upgrade);
    live.filter(|place| place.window == window.window_handle())
        .collect()
}

/// Ends once each page in the window has its picture or has failed at it. `None` with no page.
pub(crate) fn picture_pages(window: &Window, cx: &App) -> Option<impl Future<Output = ()> + use<>> {
    let places = places_in(window, cx);
    if places.is_empty() {
        return None;
    }
    let reading: Vec<_> = places
        .into_iter()
        .map(|place| {
            let (ask, came) = oneshot::channel();
            (place.asks)(ask);
            place.read_picture(came)
        })
        .collect();
    Some(async {
        for picture in reading {
            picture.await;
        }
    })
}

/// The pictures taken since the last call, each with its page's place.
pub(crate) fn take_page_pictures(window: &Window, cx: &App) -> Vec<(Bounds<Pixels>, RgbaImage)> {
    places_in(window, cx)
        .into_iter()
        .filter_map(|place| Some((place.bounds.get(), place.picture.take()?)))
        .collect()
}
