//! Pictures of the pages in a window, for a capture of it: GPUI's own leaves their places clear.
//! docs/design/files/rendered-tabs.md.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use gpui::{
    AnyWindowHandle, App, Bounds, Div, Global, IntoElement, ParentElement, Pixels, Styled, Window,
    canvas, div,
};
use image::RgbaImage;
use multishell_webview::PageEvent;
use tokio::sync::{oneshot, watch};

use crate::Logger;

/// Answers with the bytes of an image, or is dropped where there is none.
pub(super) type PictureAsk = oneshot::Sender<Vec<u8>>;

/// Whether a page has something to picture. One out of sight only loads, and never paints.
#[derive(Clone)]
pub(super) struct PageDrawn(watch::Sender<bool>);

impl PageDrawn {
    pub(super) fn not_yet() -> PageDrawn {
        PageDrawn(watch::Sender::new(false))
    }

    /// `on_event`, with each event heard here before it.
    pub(super) fn hearing(
        &self,
        on_event: impl Fn(PageEvent) + 'static,
    ) -> impl Fn(PageEvent) + 'static {
        let drawn = self.clone();
        move |event| {
            drawn.hear(&event);
            on_event(event);
        }
    }

    fn hear(&self, event: &PageEvent) {
        match event {
            PageEvent::Painted | PageEvent::Loaded => self.0.send_replace(true),
            PageEvent::ProcessEnded => self.0.send_replace(false),
            PageEvent::TextRead(_) | PageEvent::Scrolled(_) | PageEvent::LinkClicked(_) => return,
        };
    }

    async fn wait(&self) {
        let mut told = self.0.subscribe();
        let _never_closed_while_held = told.wait_for(|is_drawn| *is_drawn).await;
    }
}

/// Where a page was last drawn, and its picture once one is asked for.
pub(super) struct PagePlace {
    window: AnyWindowHandle,
    bounds: Cell<Bounds<Pixels>>,
    drawn: PageDrawn,
    on_picture_ask: Box<dyn Fn(PictureAsk)>,
    log: Logger,
    picture: RefCell<Option<RgbaImage>>,
}

#[derive(Default)]
struct PagePlaces(Vec<Weak<PagePlace>>);

impl Global for PagePlaces {}

impl PagePlace {
    pub(super) fn new(
        window: &Window,
        drawn: PageDrawn,
        on_picture_ask: impl Fn(PictureAsk) + 'static,
        log: Logger,
        cx: &mut App,
    ) -> Rc<PagePlace> {
        let place = Rc::new(PagePlace {
            window: window.window_handle(),
            bounds: Cell::default(),
            drawn,
            on_picture_ask: Box::new(on_picture_ask),
            log,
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
            .child(notes_bounds.absolute().inset_0())
    }

    async fn read_picture(self: Rc<Self>) {
        self.drawn.wait().await;
        let (ask, came) = oneshot::channel();
        (self.on_picture_ask)(ask);
        let Ok(bytes) = came.await else {
            return;
        };
        match image::load_from_memory(&bytes) {
            Ok(picture) => {
                self.picture.replace(Some(picture.into_rgba8()));
            }
            Err(error) => (self.log)("reading a page's picture", &error),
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
        .map(|place| cx.spawn(async move |_| place.read_picture().await))
        .collect();
    Some(async {
        for picture in reading {
            picture.await;
        }
    })
}

/// The pictures taken since the last call, each with its page's place.
pub fn take_page_pictures(window: &Window, cx: &App) -> Vec<(Bounds<Pixels>, RgbaImage)> {
    places_in(window, cx)
        .into_iter()
        .filter_map(|place| Some((place.bounds.get(), place.picture.take()?)))
        .collect()
}
