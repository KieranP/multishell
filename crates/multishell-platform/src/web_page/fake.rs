use std::cell::RefCell;
use std::ops::Range;
use std::rc::{Rc, Weak};

use gpui::{App, FocusHandle, Global, Hsla, IntoElement, Window, div, prelude::*};
use multishell_webview::{ImageRequest, PageEvent, PageImage, TypedImage};
use tokio::sync::oneshot;

use super::picture::{PageDrawn, PagePlace, PictureAsk};
use crate::Logger;

#[derive(Clone, Debug, PartialEq)]
pub enum PageRequest {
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
pub struct FakePage {
    pub path: String,
    asked: RefCell<Vec<PageRequest>>,
    on_event: Box<dyn Fn(PageEvent)>,
    on_image_request: Box<dyn Fn(ImageRequest)>,
    pictures_asked: RefCell<Vec<PictureAsk>>,
}

/// What came of an image a page asked for, `None` until it is answered.
pub type ImageAnswer = Rc<RefCell<Option<Option<TypedImage>>>>;

impl FakePage {
    pub fn tell(&self, event: PageEvent) {
        (self.on_event)(event);
    }

    pub fn take_pictures_asked(&self) -> Vec<PictureAsk> {
        self.pictures_asked.take()
    }

    /// The view waits for the image until the sender is dropped.
    pub fn ask_for(&self, image: PageImage) -> (ImageAnswer, oneshot::Sender<()>) {
        let (stops_when_dropped, stopped) = oneshot::channel();
        let answer = ImageAnswer::default();
        let answered = answer.clone();
        let on_answer = move |image| {
            answered.replace(Some(image));
        };
        (self.on_image_request)(ImageRequest::new(image, stopped, on_answer));
        (answer, stops_when_dropped)
    }

    /// What was asked since the last call, oldest first.
    pub fn take_asked(&self) -> Vec<PageRequest> {
        self.asked.take()
    }
}

#[derive(Default)]
struct FakePages(Vec<Weak<FakePage>>);

impl Global for FakePages {}

/// The pages not yet dropped, in the order they were made.
pub fn web_pages_for_test(cx: &App) -> Vec<Rc<FakePage>> {
    cx.try_global::<FakePages>()
        .map(|made| made.0.iter().filter_map(Weak::upgrade).collect())
        .unwrap_or_default()
}

pub struct WebPage {
    page: Rc<FakePage>,
    focus_handle: FocusHandle,
    place: Rc<PagePlace>,
}

impl WebPage {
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
        let page = Rc::new(FakePage {
            path: page_path.to_owned(),
            asked: RefCell::default(),
            on_event: Box::new(on_event),
            on_image_request: Box::new(on_image_request),
            pictures_asked: RefCell::default(),
        });
        let made = cx.default_global::<FakePages>();
        made.0.push(Rc::downgrade(&page));
        let pictured = Rc::downgrade(&page);
        let on_picture_ask = move |ask| {
            if let Some(page) = pictured.upgrade() {
                page.pictures_asked.borrow_mut().push(ask);
            }
        };
        Some(WebPage {
            place: PagePlace::new(window, drawn, on_picture_ask, log, cx),
            page,
            focus_handle: cx.focus_handle(),
        })
    }

    pub fn load(&self, html: &str) {
        self.ask(PageRequest::Load(html.to_owned()));
    }

    pub fn scroll_to(&self, offset: f64) {
        self.ask(PageRequest::ScrollTo(offset));
    }

    pub fn paint_find(&self, matches: &[Range<usize>], selected: Option<usize>, reveals: bool) {
        self.ask(PageRequest::PaintFind {
            matches: matches.to_vec(),
            selected,
            reveals,
        });
    }

    pub fn copy_selection(&self) {
        self.ask(PageRequest::CopySelection);
    }

    pub fn select_all(&self) {
        self.ask(PageRequest::SelectAll);
    }

    pub fn set_background(&self, _: Hsla, _: &mut App) {}

    pub fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }

    /// Keeps the mouse from what is behind it, as GPUI has a view of the system's do.
    pub fn element(&self) -> impl IntoElement + use<> {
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
