//! A file's page as its tab's Rendered side: laid out and painted off the main thread, and
//! drawn in bands near what is in view. See Docs/design/files/rendered-tabs.md.

mod bands;
mod open_page;
mod page_images;
mod page_source;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::io;
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AsyncApp, Axis, BackgroundExecutor, Context, EventEmitter, IntoElement, Pixels, Render,
    RenderImage, ScrollHandle, Size, Task, WeakEntity, Window, canvas, div, img, prelude::*, px,
};
use image::{Frame, RgbaImage};
use multishell_core::model::worktree::WorktreeId;
use multishell_rendered_page::{PageNotDrawn, PagePixels, PageSize, PageViewport};
use tokio::sync::watch;

pub(super) use page_source::{PageSource, RenderedFileKind, page_style};

use super::diff_view::RowColors;
use super::text_keys::{ScrollText, Stride, scroll_by};
use crate::app::log_error;
use crate::appearance::Appearance;
use crate::components::scroll_bar::scroll_bar;
use bands::{BAND_HEIGHT, area_of, bands_in_view, bands_kept, missing_bands};
use open_page::{LaidOut, OpenPage};
use page_images::PageImages;

/// How long a page opened over nothing is held back for images that come at once, so it does
/// not shift as they do.
const FIRST_PAGE_PATIENCE: Duration = Duration::from_millis(150);
/// The same where the file's last page stays up meanwhile.
const NEXT_PAGE_PATIENCE: Duration = Duration::from_secs(1);
/// What a browser scrolls by for an arrow key.
const ARROW_KEY_STEP: f32 = 40.0;
const SCROLL_BAR: &str = "rendered-page-scroll-bar";

/// A file's page was opened and drawn, which took this long.
pub(super) struct PageBuilt(pub(super) Duration);

#[derive(Debug, thiserror::Error)]
enum DrawFailure {
    #[error("starting the page's thread: {0}")]
    Thread(#[from] io::Error),
    #[error(transparent)]
    Ended(#[from] PageNotDrawn),
}

/// What the view shows of its page, in device pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
struct SeenArea {
    width: u32,
    height: u32,
    top: u32,
    scale: f32,
}

struct ShownPage {
    page: Arc<OpenPage>,
    source: PageSource,
    viewport: PageViewport,
    size: PageSize,
    bands: BTreeMap<u32, Arc<RenderImage>>,
}

pub(super) struct RenderedPage {
    path: String,
    images: PageImages,
    source: PageSource,
    /// `None` until the view is first laid out.
    seen: Option<SeenArea>,
    shown: Option<ShownPage>,
    /// The page drawn again or bands of it painted, one at a time, as a document holds one
    /// layout and paints from it.
    drawing: Option<Task<()>>,
    has_new_images: bool,
    awaiting_images: Option<Task<()>>,
    is_undrawable: bool,
    scroll: ScrollHandle,
}

impl EventEmitter<PageBuilt> for RenderedPage {}

impl RenderedPage {
    pub(super) fn new(
        worktree: &WorktreeId,
        path: String,
        source: PageSource,
        cx: &mut Context<RenderedPage>,
    ) -> RenderedPage {
        cx.on_release(|page, cx| page.take_page_down(cx)).detach();
        RenderedPage {
            path,
            images: PageImages::of(worktree, cx),
            source,
            seen: None,
            shown: None,
            drawing: None,
            has_new_images: false,
            awaiting_images: None,
            is_undrawable: false,
            scroll: ScrollHandle::new(),
        }
    }

    pub(super) fn text(&self) -> Arc<str> {
        self.source.text.clone()
    }

    /// Whether its thread ended, as no page is known to make it do.
    pub(super) fn is_undrawable(&self) -> bool {
        self.is_undrawable
    }

    /// The pixels kept, the page's own document not being measured.
    pub(super) fn memory(&self) -> u64 {
        self.shown
            .iter()
            .flat_map(|shown| shown.bands.values())
            .filter_map(|band| band.as_bytes(0))
            .map(|bytes| bytes.len() as u64)
            .sum()
    }

    /// The page shown stays up until the one for `source` is drawn.
    pub(super) fn set_source(&mut self, source: PageSource, cx: &mut Context<RenderedPage>) {
        if self.source == source {
            return;
        }
        self.source = source;
        self.is_undrawable = false;
        self.drawing = None;
        settle_after_this_frame(cx);
    }

    pub(super) fn scroll_by_key(&self, action: &ScrollText, cx: &mut Context<RenderedPage>) {
        let height = f32::from(self.scroll.bounds().size.height);
        let distance = match action.stride {
            Stride::Character | Stride::Row => ARROW_KEY_STEP,
            Stride::Page => (height - ARROW_KEY_STEP).max(ARROW_KEY_STEP),
            Stride::Whole => f32::INFINITY,
        };
        scroll_by(&self.scroll, distance, action.direction);
        cx.notify();
    }

    fn see(&mut self, view: Size<Pixels>, scale: f32, cx: &mut Context<RenderedPage>) {
        let device = |points: Pixels| (f32::from(points) * scale).round() as u32;
        let seen = SeenArea {
            width: device(view.width),
            height: device(view.height),
            top: device(-self.scroll.offset().y),
            scale,
        };
        if seen.width > 0 && seen.height > 0 && self.seen != Some(seen) {
            self.seen = Some(seen);
            settle_after_this_frame(cx);
        }
    }

    /// Starts what brings the page up to its source and the view, one step at a time. Not
    /// within a frame, where a band dropped would stay in the window's atlas.
    fn settle(&mut self, cx: &mut Context<RenderedPage>) {
        self.drop_far_bands(cx);
        let Some(seen) = self.seen else { return };
        if self.drawing.is_some() || self.is_undrawable {
            return;
        }
        let viewport = PageViewport {
            width: seen.width,
            height: seen.height,
            scale: seen.scale,
            is_dark: self.source.style.is_dark(),
        };
        let shown = self
            .shown
            .as_ref()
            .filter(|shown| !self.has_new_images && shown.is_drawn_for(&self.source, viewport));
        match shown {
            None => self.draw_again(viewport, cx),
            Some(shown) => {
                let in_view = bands_in_view(shown.size, seen.top, seen.height);
                let is_painted = |band| shown.bands.contains_key(&band);
                if let Some(missing) = missing_bands(shown.size, &in_view, is_painted) {
                    self.paint_missing(missing, cx);
                }
            }
        }
    }

    fn draw_again(&mut self, viewport: PageViewport, cx: &mut Context<RenderedPage>) {
        self.has_new_images = false;
        let shown = self.shown.as_ref();
        let open = shown
            .filter(|shown| shown.source == self.source)
            .map(|shown| shown.page.clone());
        let is_new = open.is_none();
        let order = DrawOrder {
            patience: match (is_new, shown) {
                (false, _) => Duration::ZERO,
                (true, None) => FIRST_PAGE_PATIENCE,
                (true, Some(_)) => NEXT_PAGE_PATIENCE,
            },
            open,
            source: self.source.clone(),
            path: self.path.clone(),
            images: self.images.clone(),
            viewport,
        };
        self.drawing = Some(cx.spawn(async move |view, cx| {
            let drawn = order.draw(&view, cx).await;
            let _gone = view.update(cx, |view, cx| {
                view.drawing = None;
                match drawn {
                    Ok(drawn) => {
                        if is_new {
                            cx.emit(PageBuilt(drawn.cost));
                        }
                        view.put_up(drawn, cx);
                        view.settle(cx);
                    }
                    Err(error) => view.give_up(&error, cx),
                }
                cx.notify();
            });
        }));
    }

    fn put_up(&mut self, drawn: DrawnAgain, cx: &mut Context<RenderedPage>) {
        self.take_page_down(cx);
        self.shown = Some(drawn.shown);
        self.awaiting_images = drawn.later_images.map(|mut later_images| {
            cx.spawn(async move |view, cx| {
                if later_images.changed().await.is_err() {
                    return;
                }
                let _gone = view.update(cx, |view, cx| {
                    view.has_new_images = true;
                    view.settle(cx);
                });
            })
        });
    }

    fn paint_missing(&mut self, missing: Range<u32>, cx: &mut Context<RenderedPage>) {
        let Some(shown) = &self.shown else { return };
        let (page, size, width) = (shown.page.clone(), shown.size, shown.viewport.width);
        let executor = cx.background_executor().clone();
        self.drawing = Some(cx.spawn(async move |view, cx| {
            let painted = painted_bands(&page, missing, size, width, &executor).await;
            let _gone = view.update(cx, |view, cx| {
                view.drawing = None;
                match painted {
                    Ok(painted) => {
                        if let Some(shown) = &mut view.shown {
                            shown.bands.extend(painted);
                        }
                        view.settle(cx);
                    }
                    Err(error) => view.give_up(&error, cx),
                }
                cx.notify();
            });
        }));
    }

    fn give_up(&mut self, error: &DrawFailure, cx: &mut Context<RenderedPage>) {
        log_error("drawing a rendered page", error);
        self.is_undrawable = true;
        self.take_page_down(cx);
    }

    fn drop_far_bands(&mut self, cx: &mut Context<RenderedPage>) {
        let (Some(shown), Some(seen)) = (&mut self.shown, self.seen) else {
            return;
        };
        let in_view = bands_in_view(shown.size, seen.top, seen.height);
        let kept = bands_kept(shown.size, &in_view);
        let (near, far) = std::mem::take(&mut shown.bands)
            .into_iter()
            .partition(|(band, _)| kept.contains(band));
        shown.bands = near;
        drop_bands(far, cx);
    }

    fn take_page_down(&mut self, cx: &mut gpui::App) {
        if let Some(shown) = self.shown.take() {
            drop_bands(shown.bands, cx);
        }
    }
}

impl ShownPage {
    fn is_drawn_for(&self, source: &PageSource, viewport: PageViewport) -> bool {
        let fits = match source.kind {
            // It is laid out by its width alone.
            RenderedFileKind::Markdown => {
                let height = viewport.height;
                PageViewport {
                    height,
                    ..self.viewport
                } == viewport
            }
            RenderedFileKind::Svg => self.viewport == viewport,
        };
        fits && self.source == *source
    }
}

/// Once the window is whole again, as a band is dropped from no atlas of one being drawn.
fn settle_after_this_frame(cx: &mut Context<RenderedPage>) {
    let view = cx.entity();
    cx.defer(move |cx| view.update(cx, RenderedPage::settle));
}

/// Else the window's atlas would keep their textures as long as the window.
fn drop_bands(bands: BTreeMap<u32, Arc<RenderImage>>, cx: &mut gpui::App) {
    for band in bands.into_values() {
        cx.drop_image(band, None);
    }
}

struct DrawOrder {
    /// The document to lay out again, where the source is what it was opened from.
    open: Option<Arc<OpenPage>>,
    source: PageSource,
    path: String,
    images: PageImages,
    viewport: PageViewport,
    patience: Duration,
}

struct DrawnAgain {
    shown: ShownPage,
    /// `None` where no image is still to come.
    later_images: Option<watch::Receiver<()>>,
    cost: Duration,
}

impl DrawOrder {
    /// The page with what `view` shows of it painted, so it can take the last one's place whole.
    async fn draw(
        self,
        view: &WeakEntity<RenderedPage>,
        cx: &mut AsyncApp,
    ) -> Result<DrawnAgain, DrawFailure> {
        let executor = cx.background_executor().clone();
        let mut cost = Duration::ZERO;
        let page = match self.open {
            Some(page) => page,
            None => {
                let source = self.source.clone();
                let began = Instant::now();
                let html = executor.spawn(async move { source.html() }).await;
                cost += began.elapsed();
                Arc::new(OpenPage::open(html, &self.path, &self.images)?)
            }
        };
        let LaidOut {
            layout,
            later_images,
        } = page
            .lay_out(self.viewport, self.patience, &executor, &mut cost)
            .await?;
        let size = layout.size;
        let seen = view.read_with(cx, |view, _| view.seen).ok().flatten();
        let in_view = seen.map_or(0..0, |seen| bands_in_view(size, seen.top, seen.height));
        let began = Instant::now();
        let bands = painted_bands(&page, in_view, size, self.viewport.width, &executor).await?;
        cost += began.elapsed();
        Ok(DrawnAgain {
            shown: ShownPage {
                page,
                source: self.source,
                viewport: self.viewport,
                size,
                bands,
            },
            later_images: layout.awaits_images.then_some(later_images),
            cost,
        })
    }
}

async fn painted_bands(
    page: &OpenPage,
    bands: Range<u32>,
    size: PageSize,
    width: u32,
    executor: &BackgroundExecutor,
) -> Result<BTreeMap<u32, Arc<RenderImage>>, DrawFailure> {
    if bands.is_empty() {
        return Ok(BTreeMap::new());
    }
    let pixels = page.paint(area_of(&bands, size, width)).await?;
    let cut = executor.spawn(async move { cut_into_bands(&pixels, bands.start) });
    Ok(cut.await)
}

fn cut_into_bands(pixels: &PagePixels, first: u32) -> BTreeMap<u32, Arc<RenderImage>> {
    let row = pixels.width as usize * 4;
    pixels
        .bgra
        .chunks(row * BAND_HEIGHT as usize)
        .zip(first..)
        .filter_map(|(bytes, band)| {
            let height = u32::try_from(bytes.len() / row).ok()?;
            let image = RgbaImage::from_raw(pixels.width, height, bytes.to_vec())?;
            Some((band, Arc::new(RenderImage::new(vec![Frame::new(image)]))))
        })
        .collect()
}

impl Render for RenderedPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<RenderedPage>) -> impl IntoElement {
        let thumb = RowColors::of(cx.global::<Appearance>().theme).scroll_thumb();
        let page = self.shown.as_ref().map(|shown| {
            let points = |device: u32| px(device as f32 / shown.viewport.scale);
            let bands = shown.bands.iter().map(|(band, image)| {
                let size = image.size(0).map(|side| side.0.unsigned_abs());
                img(image.clone())
                    .absolute()
                    .left_0()
                    .top(points(band * BAND_HEIGHT))
                    .w(points(size.width))
                    .h(points(size.height))
            });
            div()
                .relative()
                .w_full()
                .h(points(shown.size.height))
                .children(bands)
        });
        let view = cx.entity();
        let measure = canvas(
            move |bounds, window, cx| {
                let scale = window.scale_factor();
                view.update(cx, |view, cx| view.see(bounds.size, scale, cx));
            },
            |_, (), _, _| {},
        );
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .child(
                div()
                    .id("rendered-page")
                    .debug_selector(|| "rendered-page".to_owned())
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(page),
            )
            // After the page, whose scroll is held to its new length as it is laid out.
            .child(measure.absolute().size_full())
            .child(scroll_bar(
                SCROLL_BAR,
                Axis::Vertical,
                self.scroll.clone(),
                thumb,
                window,
                cx,
            ))
    }
}
