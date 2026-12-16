use std::cell::RefCell;
use std::rc::{Rc, Weak};

use gpui::{App, FocusHandle, Global, Hsla, IntoElement, Window, div, prelude::*};
use multishell_rendered_page::PageEvent;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PageRequest {
    Load(String),
    ScrollTo(f64),
    CopySelection,
    SelectAll,
}

/// Keeps what is asked of it, and tells what a test has it tell.
pub(crate) struct FakePage {
    pub(crate) path: String,
    asked: RefCell<Vec<PageRequest>>,
    hears: Box<dyn Fn(PageEvent)>,
}

impl FakePage {
    pub(crate) fn tell(&self, event: PageEvent) {
        (self.hears)(event);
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
}

impl WebPage {
    pub(crate) fn new(
        page_path: &str,
        hears: impl Fn(PageEvent) + 'static,
        _: &mut Window,
        cx: &mut App,
    ) -> Option<WebPage> {
        let page = Rc::new(FakePage {
            path: page_path.to_owned(),
            asked: RefCell::default(),
            hears: Box::new(hears),
        });
        let made = cx.default_global::<FakePages>();
        made.0.push(Rc::downgrade(&page));
        Some(WebPage {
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
        div()
            .track_focus(&self.focus_handle)
            .debug_selector(|| "web-page".to_owned())
            .size_full()
            .occlude()
    }

    fn ask(&self, request: PageRequest) {
        self.page.asked.borrow_mut().push(request);
    }
}
