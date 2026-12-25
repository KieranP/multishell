//! A text system for tests, which notes the font each text is shaped in.

use std::borrow::Cow;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use gpui::{
    Bounds, DevicePixels, Font, FontId, FontMetrics, FontRun, GlyphId, LineLayout, NoopTextSystem,
    Pixels, PlatformTextSystem, RenderGlyphParams, Size, TextRenderingMode,
};

pub(crate) const NARROW_FAMILY: &str = "Narrow Mono";
pub(crate) const WIDE_FAMILY: &str = "Wide Mono";
pub(crate) const WIDE_FONT: FontId = FontId(2);

/// Two families installed, one with twice the other's advance and no `─`.
pub(crate) struct TwoFamilies {
    noop: NoopTextSystem,
    /// Each text shaped and the font its first run asked for.
    pub(crate) shaped: Mutex<Vec<(String, FontId)>>,
    pub(crate) installed_later: Mutex<Vec<String>>,
    pub(crate) times_listed: AtomicUsize,
}

impl TwoFamilies {
    pub(crate) fn new() -> TwoFamilies {
        TwoFamilies {
            noop: NoopTextSystem::new(),
            shaped: Mutex::default(),
            installed_later: Mutex::default(),
            times_listed: AtomicUsize::default(),
        }
    }
}

impl PlatformTextSystem for TwoFamilies {
    fn add_fonts(&self, fonts: Vec<Cow<'static, [u8]>>) -> gpui::Result<()> {
        self.noop.add_fonts(fonts)
    }

    fn all_font_names(&self) -> Vec<String> {
        self.times_listed.fetch_add(1, Ordering::Relaxed);
        let mut names = vec![NARROW_FAMILY.to_owned(), WIDE_FAMILY.to_owned()];
        names.extend(self.installed_later.lock().unwrap().iter().cloned());
        names
    }

    fn font_id(&self, descriptor: &Font) -> gpui::Result<FontId> {
        if descriptor.family == WIDE_FAMILY {
            return Ok(WIDE_FONT);
        }
        self.noop.font_id(descriptor)
    }

    fn font_metrics(&self, font_id: FontId) -> FontMetrics {
        self.noop.font_metrics(font_id)
    }

    fn typographic_bounds(&self, font_id: FontId, glyph: GlyphId) -> gpui::Result<Bounds<f32>> {
        self.noop.typographic_bounds(font_id, glyph)
    }

    fn advance(&self, font_id: FontId, glyph: GlyphId) -> gpui::Result<Size<f32>> {
        let mut advance = self.noop.advance(font_id, glyph)?;
        if font_id == WIDE_FONT {
            advance.width *= 2.0;
        }
        Ok(advance)
    }

    fn glyph_for_char(&self, font_id: FontId, character: char) -> Option<GlyphId> {
        if font_id == WIDE_FONT && character == '─' {
            return None;
        }
        self.noop.glyph_for_char(font_id, character)
    }

    fn glyph_raster_bounds(
        &self,
        params: &RenderGlyphParams,
    ) -> gpui::Result<Bounds<DevicePixels>> {
        self.noop.glyph_raster_bounds(params)
    }

    fn rasterize_glyph(
        &self,
        params: &RenderGlyphParams,
        bounds: Bounds<DevicePixels>,
    ) -> gpui::Result<(Size<DevicePixels>, Vec<u8>)> {
        self.noop.rasterize_glyph(params, bounds)
    }

    fn layout_line(&self, text: &str, font_size: Pixels, runs: &[FontRun]) -> LineLayout {
        if let Some(run) = runs.first() {
            let shaped = (text.to_owned(), run.font_id);
            self.shaped.lock().unwrap().push(shaped);
        }
        self.noop.layout_line(text, font_size, runs)
    }

    fn recommended_rendering_mode(&self, font_id: FontId, font_size: Pixels) -> TextRenderingMode {
        self.noop.recommended_rendering_mode(font_id, font_size)
    }
}
