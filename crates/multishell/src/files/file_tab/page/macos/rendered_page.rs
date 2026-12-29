//! A file's page: built off the main thread, shown in WebKit's view, its links opened and its
//! scroll kept. See docs/design/files/rendered-tabs.md.

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    Context, EventEmitter, FocusHandle, IntoElement, ParentElement, Render, Styled, Task, Window,
    div, prelude::*,
};
use multishell_core::model::worktree::WorktreeId;
use multishell_platform::web_page::WebPage;
use multishell_platform::{beep, is_capturing_window};
use multishell_ui::appearance::Appearance;
use multishell_webview::{ImageRequest, PageEvent, PageLink};
use tokio::sync::mpsc;

use super::PageMemory;
use super::page_text::utf16_ranges;
use crate::app::log_error;
use crate::dialogs::alerts::open_link;
use crate::files::diff::find_matches::FindState;
use crate::files::file_tab::page_images::ImageSources;
use crate::files::file_tab::page_source::PageSource;
use crate::files::file_tab::view::notice;
use crate::files::row_colors::RowColors;
use crate::words::t;
use crate::workspace::open_file_in_tab;

/// The page's HTML was made, which took this long.
pub(super) struct PageBuilt(pub(super) Duration);

/// The page told its text, which a find searches.
pub(super) struct PageTextRead;

pub(super) struct RenderedPage {
    worktree: WorktreeId,
    source: PageSource,
    web_page: Option<WebPage>,
    focus_handle: FocusHandle,
    building: Option<Task<()>>,
    memory: Rc<PageMemory>,
    is_loaded: bool,
    /// `None` until the page of the file's text as it is now has told it.
    searched_text: Option<Arc<str>>,
    /// `None` until a search of `searched_text`.
    find: Option<FindState>,
    /// Over the view, which is white until WebKit first draws, some 65 ms past a first page's load.
    is_covered: bool,
    _hears_page: Task<()>,
    _reads_images: Task<()>,
}

impl EventEmitter<PageBuilt> for RenderedPage {}
impl EventEmitter<PageTextRead> for RenderedPage {}

impl RenderedPage {
    pub(super) fn new(
        worktree: WorktreeId,
        path: &str,
        source: PageSource,
        memory: Rc<PageMemory>,
        window: &mut Window,
        cx: &mut Context<RenderedPage>,
    ) -> RenderedPage {
        // WebKit can call from within a call of ours, when the app is already held.
        let (tells, mut told) = mpsc::unbounded_channel();
        let on_event = move |event| {
            let _page_gone = tells.send(event);
        };
        let (asks, mut asked) = mpsc::unbounded_channel();
        let on_image_request = move |request| {
            let _page_gone = asks.send(request);
        };
        let web_page = WebPage::new(path, on_event, on_image_request, log_error, window, cx);
        let reads_images = cx.spawn(async move |page, cx| {
            while let Some(request) = asked.recv().await {
                if page
                    .update(cx, |page, cx| page.read_image(request, cx))
                    .is_err()
                {
                    return;
                }
            }
        });
        let hears_page = cx.spawn(async move |page, cx| {
            while let Some(event) = told.recv().await {
                if page.update(cx, |page, cx| page.hear(event, cx)).is_err() {
                    return;
                }
            }
        });
        let focus_handle = web_page
            .as_ref()
            .map_or_else(|| cx.focus_handle(), |web_page| web_page.focus_handle(cx));
        let mut page = RenderedPage {
            worktree,
            source,
            web_page,
            focus_handle,
            building: None,
            memory,
            is_loaded: false,
            searched_text: None,
            find: None,
            is_covered: true,
            _hears_page: hears_page,
            _reads_images: reads_images,
        };
        page.build(cx);
        page
    }

    pub(super) fn source_text(&self) -> Arc<str> {
        self.source.text.clone()
    }

    pub(super) fn searched_text(&self) -> Option<Arc<str>> {
        self.searched_text.clone()
    }

    pub(super) fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    pub(super) fn copy_selection(&self) {
        if let Some(web_page) = &self.web_page {
            web_page.copy_selection();
        }
    }

    pub(super) fn select_all(&self) {
        if let Some(web_page) = &self.web_page {
            web_page.select_all();
        }
    }

    /// The page shown stays up until the one for `source` is built.
    pub(super) fn set_source(&mut self, source: PageSource, cx: &mut Context<RenderedPage>) {
        if self.source == source {
            return;
        }
        if self.source.text != source.text {
            self.searched_text = None;
        }
        self.is_loaded = false;
        self.source = source;
        self.build(cx);
    }

    /// A re-read marks the matches again, and only a new find or a step scrolls to one.
    pub(super) fn show_find(&mut self, find: &FindState) {
        if self.searched_text.is_none() {
            return;
        }
        if self.find.as_ref() != Some(find) || self.memory.owes_reveal.get() {
            self.find = Some(find.clone());
            self.paint_find();
        }
    }

    fn paint_find(&self) {
        let (true, Some(text), Some(find), Some(web_page)) = (
            self.is_loaded,
            &self.searched_text,
            &self.find,
            &self.web_page,
        ) else {
            return;
        };
        let matches = utf16_ranges(text, find.matches.iter().map(|it| &it.range));
        let reveals = self.memory.owes_reveal.take();
        web_page.paint_find(&matches, find.selected, reveals);
    }

    fn build(&mut self, cx: &mut Context<RenderedPage>) {
        if let Some(web_page) = &self.web_page {
            let background = RowColors::of(cx.global::<Appearance>().theme).background();
            web_page.set_background(background, cx);
        }
        let source = self.source.clone();
        self.building = Some(cx.spawn(async move |page, cx| {
            let built = cx.background_spawn(async move {
                let began = Instant::now();
                (source.html(), began.elapsed())
            });
            let (html, cost) = built.await;
            let _page_gone = page.update(cx, |page, cx| {
                page.building = None;
                cx.emit(PageBuilt(cost));
                if let Some(web_page) = &page.web_page {
                    web_page.load(&html);
                }
            });
        }));
    }

    fn hear(&mut self, event: PageEvent, cx: &mut Context<RenderedPage>) {
        match event {
            PageEvent::Painted => self.cover(false, cx),
            PageEvent::TextRead(text) => {
                self.searched_text = Some(text.into());
                self.find = None;
                cx.emit(PageTextRead);
            }
            PageEvent::Loaded => {
                self.is_loaded = true;
                let scroll = self.memory.scroll.get();
                if let Some(web_page) = self.web_page.as_ref().filter(|_| scroll > 0.0) {
                    web_page.scroll_to(scroll);
                }
                self.paint_find();
            }
            PageEvent::Scrolled(offset) => self.memory.scroll.set(offset),
            PageEvent::LinkClicked(link) => self.follow(&link, cx),
            PageEvent::ProcessEnded => {
                self.is_loaded = false;
                self.cover(true, cx);
            }
        }
    }

    /// Not held here: it ends as the view stops waiting, which dropping the view has it do.
    fn read_image(&self, request: ImageRequest, cx: &mut Context<RenderedPage>) {
        let read = ImageSources::of(&self.worktree, cx).read_on_runtime(request.image().clone());
        cx.foreground_executor()
            .spawn(request.answer_with(read))
            .detach();
    }

    fn cover(&mut self, is_covered: bool, cx: &mut Context<RenderedPage>) {
        if self.is_covered != is_covered {
            self.is_covered = is_covered;
            cx.notify();
        }
    }

    fn follow(&self, link: &PageLink, cx: &mut Context<RenderedPage>) {
        match link {
            PageLink::WithinPage => {}
            PageLink::WorktreeFile(path) => open_file_in_tab(&self.worktree, path, cx),
            PageLink::WebPage(url) => open_link(url, cx),
            PageLink::Refused => beep(cx),
        }
    }
}

impl Render for RenderedPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<RenderedPage>) -> impl IntoElement {
        let appearance = cx.global::<Appearance>();
        let background = RowColors::of(appearance.theme).background();
        let Some(web_page) = &self.web_page else {
            let text = t!("file-page-undrawable-notice");
            return notice(&text, None, appearance.theme, appearance.metrics);
        };
        // A page out of sight never paints, and its picture is there once it has loaded.
        let is_pictured = self.is_loaded && is_capturing_window(cx);
        div()
            .debug_selector(|| "rendered-page".to_owned())
            .relative()
            .size_full()
            .child(web_page.element())
            .when(self.is_covered && !is_pictured, |page| {
                page.child(
                    div()
                        .debug_selector(|| "page-cover".to_owned())
                        .absolute()
                        .inset_0()
                        .bg(background),
                )
            })
            .into_any_element()
    }
}
