//! One page's document while a tab shows it, laid out again as its images come.

use std::io;
use std::time::{Duration, Instant};

use gpui::{BackgroundExecutor, FutureExt};
use multishell_rendered_page::{
    DrawnPage, PageArea, PageLayout, PageNotDrawn, PagePixels, PageViewport,
};
use tokio::sync::watch;

use super::page_images::PageImages;
use crate::terminal::EMBEDDED_FACES;

/// A page and the images it asked for, which stop being fetched as it drops.
pub(super) struct OpenPage {
    page: DrawnPage,
    images_arrived: watch::Receiver<()>,
    _is_open: watch::Sender<()>,
}

/// A layout, and what hears of the images that come after it.
pub(super) struct LaidOut {
    pub(super) layout: PageLayout,
    pub(super) later_images: watch::Receiver<()>,
}

impl OpenPage {
    pub(super) fn open(html: String, path: &str, images: &PageImages) -> io::Result<OpenPage> {
        let (is_open, page_open) = watch::channel(());
        let (arrived, images_arrived) = watch::channel(());
        let page = DrawnPage::open(
            html,
            path,
            &EMBEDDED_FACES,
            images.loader(page_open),
            move || {
                arrived.send_replace(());
            },
        )?;
        Ok(OpenPage {
            page,
            images_arrived,
            _is_open: is_open,
        })
    }

    /// Laid out again as images come, for as long as `patience`. The time spent laying out is
    /// added to `cost`, the wait for images not.
    pub(super) async fn lay_out(
        &self,
        viewport: PageViewport,
        patience: Duration,
        executor: &BackgroundExecutor,
        cost: &mut Duration,
    ) -> Result<LaidOut, PageNotDrawn> {
        let mut later_images = self.images_arrived.clone();
        let waiting_since = Instant::now();
        loop {
            later_images.mark_unchanged();
            let began = Instant::now();
            let layout = self.page.lay_out(viewport).await?;
            *cost += began.elapsed();
            let left = patience.saturating_sub(waiting_since.elapsed());
            let has_come = layout.awaits_images
                && !left.is_zero()
                && matches!(
                    later_images.changed().with_timeout(left, executor).await,
                    Ok(Ok(()))
                );
            if !has_come {
                return Ok(LaidOut {
                    layout,
                    later_images,
                });
            }
        }
    }

    pub(super) fn paint(
        &self,
        area: PageArea,
    ) -> impl Future<Output = Result<PagePixels, PageNotDrawn>> + use<> {
        self.page.paint(area)
    }
}
