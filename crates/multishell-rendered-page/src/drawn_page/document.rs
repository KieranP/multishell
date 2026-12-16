use std::sync::Arc;

use anyrender::ImageRenderer;
use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_dom::{BaseDocument, DocumentConfig, Point};
use blitz_html::HtmlDocument;
use blitz_traits::shell::{ColorScheme, Viewport};

use super::images::{AwaitedImages, ImageReply, LoadedImage, PageImages};
use super::{ImageAddress, alt_text, details, fonts, nesting};

/// The renderer counts pixels in sixteen bits.
pub(super) const LONGEST_SIDE: u32 = u16::MAX as u32;

/// What a page is laid out for, in device pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageViewport {
    pub width: u32,
    pub height: u32,
    /// Device pixels to a point.
    pub scale: f32,
    pub is_dark: bool,
}

/// In device pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageSize {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageLayout {
    pub size: PageSize,
    /// Whether images it asked for have yet to come, or to be refused.
    pub awaits_images: bool,
}

/// A part of a page, in device pixels from its top left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageArea {
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PagePixels {
    pub width: u32,
    pub height: u32,
    /// Blue, green, red and alpha, the colours multiplied by the alpha, row by row.
    pub bgra: Vec<u8>,
}

/// A page's elements and where they lie. Stays on the page's own thread.
pub(super) struct PageDocument {
    pub(super) document: BaseDocument,
    awaited: AwaitedImages,
    renderer: VelloCpuImageRenderer,
}

impl PageDocument {
    pub(super) fn parsed<Load: Fn(ImageAddress, ImageReply) + Send + Sync + 'static>(
        html: &str,
        address: String,
        own_fonts: &[&'static [u8]],
        images: PageImages<Load>,
    ) -> Self {
        let awaited = images.awaited.clone();
        let config = DocumentConfig {
            base_url: Some(address),
            font_ctx: Some(fonts::for_a_page(own_fonts)),
            net_provider: Some(Arc::new(images)),
            ..DocumentConfig::default()
        };
        let mut document = HtmlDocument::from_html(html, config).into_inner();
        nesting::flatten_past_deepest_level(&mut document);
        details::wrap_bodies(&mut document);
        Self {
            document,
            awaited,
            renderer: VelloCpuImageRenderer::new(1, 1),
        }
    }

    pub(super) fn lay_out(&mut self, viewport: PageViewport) -> PageLayout {
        self.document.set_viewport(Viewport::new(
            viewport.width.clamp(1, LONGEST_SIDE),
            viewport.height.clamp(1, LONGEST_SIDE),
            viewport.scale,
            if viewport.is_dark {
                ColorScheme::Dark
            } else {
                ColorScheme::Light
            },
        ));
        self.document.handle_messages();
        alt_text::write_for_missing_images(&mut self.document, &self.awaited.addresses());
        self.document.resolve_at_frame_time();
        PageLayout {
            size: self.size(),
            awaits_images: !self.awaited.addresses().is_empty(),
        }
    }

    /// The next layout draws it.
    pub(super) fn take(&mut self, image: LoadedImage) {
        self.awaited.addresses().remove(&image.url);
        image.apply();
    }

    fn size(&self) -> PageSize {
        let scale = self.document.viewport().scale();
        let layout = self.document.root_element().final_layout();
        let overflow = layout.scrollable_overflow_rect;
        let device = |points: f32| (points * scale).ceil() as u32;
        PageSize {
            width: device(layout.size.width.max(overflow.right())),
            height: device(layout.size.height.max(overflow.bottom())),
        }
    }

    pub(super) fn paint(&mut self, area: PageArea) -> PagePixels {
        let width = area.width.clamp(1, LONGEST_SIDE);
        let height = area.height.clamp(1, LONGEST_SIDE);
        let scale = self.document.viewport().scale_f64();
        self.document.set_viewport_scroll(Point {
            x: f64::from(area.left) / scale,
            y: f64::from(area.top) / scale,
        });
        let mut bgra = Vec::new();
        self.renderer.resize(width, height);
        let document = &mut self.document;
        self.renderer.render_to_vec(
            |scene| blitz_paint::paint_scene(scene, document, scale, width, height, 0, 0),
            &mut bgra,
        );
        for pixel in bgra.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        PagePixels {
            width,
            height,
            bgra,
        }
    }
}
