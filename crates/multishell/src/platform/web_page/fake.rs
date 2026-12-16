use std::cell::RefCell;
use std::ops::Range;
use std::rc::{Rc, Weak};

use gpui::{App, FocusHandle, Global, Hsla, IntoElement, Window, div, prelude::*};
use multishell_rendered_page::{ImageRequest, PageEvent, PageImage, TypedImage};
use tokio::sync::oneshot;

use super::picture::{PagePlace, PictureAsk};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PageRequest {
    Load(String),
    ScrollTo(f64),
    PaintFind {
        matches: Vec<Range<usize>>,
        selected: Option<usize>,
        reveals: bool,
    },
    CopySelection,
    SelectAll,
}

/// Keeps what is asked of it, and tells what a test has it tell.
pub(crate) struct FakePage {
    pub(crate) path: String,
    asked: RefCell<Vec<PageRequest>>,
    hears: Box<dyn Fn(PageEvent)>,
    asks: Box<dyn Fn(ImageRequest)>,
    pictures_asked: RefCell<Vec<PictureAsk>>,
}

/// What came of an image a page asked for, `None` until it is answered.
pub(crate) type ImageAnswer = Rc<RefCell<Option<Option<TypedImage>>>>;

impl FakePage {
    pub(crate) fn tell(&self, event: PageEvent) {
        (self.hears)(event);
    }

    pub(crate) fn take_pictures_asked(&self) -> Vec<PictureAsk> {
        self.pictures_asked.take()
    }

    /// The view waits for the image until the sender is dropped.
    pub(crate) fn ask_for(&self, image: PageImage) -> (ImageAnswer, oneshot::Sender<()>) {
        let (waits, is_dropped) = oneshot::channel();
        let answer = ImageAnswer::default();
        let answered = answer.clone();
        let hears = move |image| {
            answered.replace(Some(image));
        };
        (self.asks)(ImageRequest::new(image, is_dropped, hears));
        (answer, waits)
    }

    /// What was asked since the last call, oldest first.
    pub(crate) fn take_asked(&self) -> Vec<PageRequest> {
        self.asked.take()
    }
}

#[derive(Default)]
struct FakePages(Vec<Weak<FakePage>>);

impl Global for FakePages {}

/// The pages not yet dropped, in the order they were made.
pub(crate) fn web_pages_for_test(cx: &App) -> Vec<Rc<FakePage>> {
    cx.try_global::<FakePages>()
        .map(|made| made.0.iter().filter_map(Weak::upgrade).collect())
        .unwrap_or_default()
}

pub(crate) struct WebPage {
    page: Rc<FakePage>,
    focus_handle: FocusHandle,
    place: Rc<PagePlace>,
}

impl WebPage {
    pub(crate) fn new(
        page_path: &str,
        hears: impl Fn(PageEvent) + 'static,
        asks: impl Fn(ImageRequest) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<WebPage> {
        let page = Rc::new(FakePage {
            path: page_path.to_owned(),
            asked: RefCell::default(),
            hears: Box::new(hears),
            asks: Box::new(asks),
            pictures_asked: RefCell::default(),
        });
        let made = cx.default_global::<FakePages>();
        made.0.push(Rc::downgrade(&page));
        let pictured = Rc::downgrade(&page);
        let asks = move |ask| {
            if let Some(page) = pictured.upgrade() {
                page.pictures_asked.borrow_mut().push(ask);
            }
        };
        Some(WebPage {
            place: PagePlace::new(window, asks, cx),
            page,
            focus_handle: cx.focus_handle(),
        })
    }

    pub(crate) fn load(&self, html: &str) {
        self.ask(PageRequest::Load(html.to_owned()));
    }

    pub(crate) fn scroll_to(&self, offset: f64) {
        self.ask(PageRequest::ScrollTo(offset));
    }

    pub(crate) fn paint_find(
        &self,
        matches: &[Range<usize>],
        selected: Option<usize>,
        reveals: bool,
    ) {
        self.ask(PageRequest::PaintFind {
            matches: matches.to_vec(),
            selected,
            reveals,
        });
    }

    pub(crate) fn copy_selection(&self) {
        self.ask(PageRequest::CopySelection);
    }

    pub(crate) fn select_all(&self) {
        self.ask(PageRequest::SelectAll);
    }

    pub(crate) fn set_background(&self, _: Hsla, _: &mut App) {}

    pub(crate) fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }

    /// Keeps the mouse from what is behind it, as GPUI has a view of the system's do.
    pub(crate) fn element(&self) -> impl IntoElement + use<> {
        let page = div()
            .track_focus(&self.focus_handle)
            .debug_selector(|| "web-page".to_owned())
            .size_full()
            .occlude();
        self.place.around(page)
    }

    fn ask(&self, request: PageRequest) {
        self.page.asked.borrow_mut().push(request);
    }
}
