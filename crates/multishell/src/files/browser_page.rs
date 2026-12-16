//! The Rendered side where no system view fits in the window: a notice whose button opens the
//! page in the default browser. See Docs/design/files/rendered-tabs.md.

mod page_file;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use gpui::{AnyElement, App, Context, Global, prelude::*};
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::Client;
use multishell_rendered_page::{INLINE_IMAGES_LIMIT, InlineImage, PageImage, RemoteImages};
use tokio::runtime::Handle;
use tokio::task::JoinSet;
use tokio::time::{Instant, timeout_at};

use super::file_tab::{FileTab, Shown, client_of};
use super::file_tab_view::notice;
use super::notice::file_tab_button;
use super::page_source::{PageSource, RenderedFileKind, page_style, text_on_disk};
use crate::alert_words::page_not_opened;
use crate::app::log_error;
use crate::appearance::Appearance;
use crate::hosts::{Hosts, is_on_this_machine};
use crate::platform::open_in_browser;
use crate::words::t;
use crate::workspace::alert;
use page_file::PageFile;
#[cfg(target_os = "linux")]
pub(crate) use page_file::keep_browser_pages;

const OPEN_IN_BROWSER_SELECTOR: &str = "notice-open-in-browser";
/// For all a page's images; one that has not come by then shows its alt text.
const IMAGE_PATIENCE: Duration = Duration::from_secs(10);
const IMAGES_READ_AT_ONCE: usize = 12;

#[derive(Default)]
pub(super) struct TabBrowserPage {
    /// Kept until the tab closes, as a browser reads it after it is opened and again on a reload.
    file: Option<Arc<PageFile>>,
    is_opening: bool,
}

/// One for the run, as its limits are on all it fetches.
#[derive(Default)]
struct PageRemoteImages(Arc<RemoteImages>);

impl Global for PageRemoteImages {}

impl FileTab {
    /// With no button while a page is on its way.
    pub(super) fn draw_browser_notice(&self, cx: &mut Context<FileTab>) -> AnyElement {
        let Appearance { theme, metrics, .. } = *cx.global::<Appearance>();
        if self.browser_page.is_opening {
            return notice(&t!("file-page-opening-notice"), None, theme, metrics);
        }
        let label = t!("action-open-in-browser");
        let button = file_tab_button("file-tab-browser", label, theme)
            .debug_selector(|| OPEN_IN_BROWSER_SELECTOR.to_owned())
            .on_click(cx.listener(|tab, _, _, cx| tab.open_page_in_browser(cx)));
        notice(
            &t!("file-page-in-browser-notice"),
            Some(button),
            theme,
            metrics,
        )
    }

    fn open_page_in_browser(&mut self, cx: &mut Context<FileTab>) {
        let Shown::Text(rows) = &self.shown else {
            return;
        };
        let Some(kind) = RenderedFileKind::of(&self.path) else {
            return;
        };
        if self.browser_page.file.is_none() {
            self.browser_page.file = PageFile::of_tab(self.id, cx).map(Arc::new);
        }
        let Some(file) = self.browser_page.file.clone() else {
            return alert(&page_not_opened(&t!("error-no-page-folder")), cx);
        };
        let (rows, style, path) = (rows.clone(), page_style(cx), self.path.clone());
        let is_local = is_on_this_machine(&self.worktree, cx);
        let worktree = is_local.then(|| self.worktree.clone());
        let images = ImageSources::of(&self.worktree, cx);
        self.browser_page.is_opening = true;
        cx.notify();
        cx.spawn(async move |tab, cx| {
            let build = async move {
                let text = text_on_disk(&rows);
                let page = PageSource { kind, text, style }.browser_page(path);
                let named = page.images();
                (page, named)
            };
            let (page, named) = cx.background_spawn(build).await;
            let images = images.read_all(named).await;
            // A tab closed meanwhile has no page to open.
            if tab.upgrade().is_none() {
                return;
            }
            let write = {
                let file = file.clone();
                async move { file.write(&page.html(&images, worktree.as_deref())) }
            };
            let opened = match cx.background_spawn(write).await {
                Ok(()) => cx.update(|cx| open_in_browser(file.path(), cx)).await,
                Err(error) => Err(error.to_string()),
            };
            let _closed = tab.update(cx, |tab, cx| {
                tab.browser_page.is_opening = false;
                cx.notify();
            });
            if let Err(words) = opened {
                cx.update(|cx| alert(&page_not_opened(&words), cx));
            }
        })
        .detach();
    }
}

/// Where a page's images are read from: its worktree's host, and the web.
#[derive(Clone)]
struct ImageSources {
    worktree: WorktreeId,
    client: Option<Client>,
    remote: Arc<RemoteImages>,
    runtime: Option<Handle>,
}

impl ImageSources {
    fn of(worktree: &WorktreeId, cx: &mut App) -> ImageSources {
        ImageSources {
            worktree: worktree.clone(),
            client: client_of(worktree, cx),
            remote: cx.default_global::<PageRemoteImages>().0.clone(),
            runtime: Hosts::runtime(cx),
        }
    }

    async fn read_all(self, images: Vec<PageImage>) -> HashMap<PageImage, InlineImage> {
        let Some(runtime) = self.runtime.clone() else {
            return HashMap::new();
        };
        let read = move |image| self.clone().read(image);
        let reading = runtime.spawn(gathered(images, read, IMAGE_PATIENCE));
        reading.await.unwrap_or_else(|error| {
            log_error("reading a page's images", &error);
            HashMap::new()
        })
    }

    /// `None` for an image that is not there, is refused or did not come.
    async fn read(self, image: PageImage) -> Option<InlineImage> {
        match image {
            PageImage::Worktree(path) => {
                let bytes = self.client?.read_page_image(self.worktree, path).await;
                Some(InlineImage::of_worktree_file(&bytes.ok()??.0))
            }
            PageImage::Remote(address) => {
                let image = self.remote.fetch(&address).await.ok()?;
                Some(InlineImage::of_remote(&image))
            }
        }
    }
}

/// What came of `images` within `patience` and the room a page has for them. The worktree's are
/// asked for first, so a web host that stalls holds none of them back.
async fn gathered<Reading>(
    mut images: Vec<PageImage>,
    read: impl Fn(PageImage) -> Reading,
    patience: Duration,
) -> HashMap<PageImage, InlineImage>
where
    Reading: Future<Output = Option<InlineImage>> + Send + 'static,
{
    images.sort_by_key(|image| matches!(image, PageImage::Remote(_)));
    let deadline = Instant::now() + patience;
    let mut waiting = images.into_iter();
    let mut reading = JoinSet::new();
    let mut came = HashMap::new();
    let mut length = 0;
    loop {
        while reading.len() < IMAGES_READ_AT_ONCE
            && let Some(image) = waiting.next()
        {
            let inline = read(image.clone());
            reading.spawn(async move { Some((image, inline.await?)) });
        }
        match timeout_at(deadline, reading.join_next()).await {
            Ok(Some(Ok(Some((image, inline))))) => {
                let longer = length + inline.address().len();
                if longer <= INLINE_IMAGES_LIMIT {
                    length = longer;
                    came.insert(image, inline);
                }
            }
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => return came,
        }
    }
}

#[cfg(test)]
mod tests;
#[cfg(all(test, target_os = "macos"))]
pub(super) use tests::are_pages_opened_in_browser_for_test;
