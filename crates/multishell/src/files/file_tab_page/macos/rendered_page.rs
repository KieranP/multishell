//! A file's page: built off the main thread, shown in WebKit's view, its links opened and its
//! scroll kept. See Docs/design/files/rendered-tabs.md.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    Context, EventEmitter, FocusHandle, IntoElement, ParentElement, Render, Styled, Task, Window,
    div, prelude::*,
};
use multishell_core::model::worktree::WorktreeId;
use multishell_rendered_page::{PageEvent, PageLink};
use tokio::sync::mpsc;

use crate::appearance::Appearance;
use crate::files::diff_view::RowColors;
use crate::files::file_tab_view::notice;
use crate::files::page_source::PageSource;
use crate::platform::beep;
use crate::platform::web_page::WebPage;
use crate::words::t;
use crate::workspace::{open_file_in_tab, open_link};

/// The page's HTML was made, which took this long.
pub(super) struct PageBuilt(pub(super) Duration);

pub(super) struct RenderedPage {
    worktree: WorktreeId,
    source: PageSource,
    web_page: Option<WebPage>,
    focus_handle: FocusHandle,
    building: Option<Task<()>>,
    /// Where the page was last left, for it to come back to once loaded again.
    scroll: f64,
    /// Over the view, which is white until WebKit first draws.
    is_covered: bool,
    _hears_page: Task<()>,
}

impl EventEmitter<PageBuilt> for RenderedPage {}

impl RenderedPage {
    pub(super) fn new(
        worktree: WorktreeId,
        path: &str,
        source: PageSource,
        window: &mut Window,
        cx: &mut Context<RenderedPage>,
    ) -> RenderedPage {
        // WebKit can call from within a call of ours, when the app is already held.
        let (tells, mut told) = mpsc::unbounded_channel();
        let hears = move |event| {
            let _page_gone = tells.send(event);
        };
        let web_page = WebPage::new(path, hears, window, cx);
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
            scroll: 0.0,
            is_covered: true,
            _hears_page: hears_page,
        };
        page.build(cx);
        page
    }

    pub(super) fn text(&self) -> Arc<str> {
        self.source.text.clone()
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
        if self.source != source {
            self.source = source;
            self.build(cx);
        }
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
            PageEvent::Loaded => {
                if let Some(web_page) = self.web_page.as_ref().filter(|_| self.scroll > 0.0) {
                    web_page.scroll_to(self.scroll);
                }
                self.cover(false, cx);
            }
            PageEvent::Scrolled(offset) => self.scroll = offset,
            PageEvent::LinkClicked(link) => self.follow(&link, cx),
            PageEvent::ProcessEnded => self.cover(true, cx),
        }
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
        div()
            .debug_selector(|| "rendered-page".to_owned())
            .relative()
            .size_full()
            .child(web_page.element())
            .when(self.is_covered, |page| {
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
