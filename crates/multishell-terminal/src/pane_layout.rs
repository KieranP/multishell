//! Where a pane's grid goes in it, and what its font measures there.

use std::rc::Rc;

use gpui::{App, Bounds, Pixels, Point, Window, point, px};
use multishell_core::process_log::log_error;
use multishell_core::shared::terminal::TerminalSize;

use super::config::TerminalSettings;
use super::font_lines::font_lines;
use super::grid_geometry::{
    CellMetrics, FaceMetrics, GridInsets, SurfaceSize, balanced_insets, grid_size, surface_size,
};
use super::line_metrics::LineMetrics;
use super::symbols::SymbolMetrics;
use super::terminal_font::TerminalFonts;

/// Ghostty's guess for a font whose file does not say.
const CAP_HEIGHT_IN_ASCENTS: f32 = 0.75;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaneLayout {
    /// The pane in the window, in points.
    pub bounds: Bounds<Pixels>,
    pub insets: GridInsets,
    pub cell: CellMetrics,
    pub surface: SurfaceSize,
}

impl PaneLayout {
    /// The grid's top left in the window.
    pub fn grid_origin(&self) -> Point<Pixels> {
        self.bounds.origin + point(px(self.insets.left), px(self.insets.top))
    }
}

/// The regular face at one size, in points, measured once as each figure is asked of the
/// system.
#[derive(Clone)]
pub struct MeasuredFont {
    fonts: Rc<TerminalFonts>,
    font_size: Pixels,
    /// The font's own, which shaping spaces glyphs by.
    pub advance: f32,
    ascent: f32,
    descent: f32,
    x_height: f32,
    cap_height: f32,
}

impl MeasuredFont {
    /// `None` where the font cannot be measured, which is logged.
    pub(crate) fn new(
        fonts: Rc<TerminalFonts>,
        font_size: Pixels,
        window: &Window,
    ) -> Option<MeasuredFont> {
        let text_system = window.text_system();
        let font_id = text_system.resolve_font(&fonts.faces.regular.font);
        let advance = match text_system.em_advance(font_id, font_size) {
            Ok(advance) => f32::from(advance),
            Err(error) => {
                log_error("measuring the terminal font", &error);
                return None;
            }
        };
        let ascent = f32::from(text_system.ascent(font_id, font_size));
        let stated_cap_height = f32::from(text_system.cap_height(font_id, font_size));
        Some(MeasuredFont {
            fonts,
            font_size,
            advance,
            ascent,
            descent: f32::from(text_system.descent(font_id, font_size)).abs(),
            x_height: f32::from(text_system.x_height(font_id, font_size)),
            cap_height: if stated_cap_height > 0.0 {
                stated_cap_height
            } else {
                CAP_HEIGHT_IN_ASCENTS * ascent
            },
        })
    }

    pub(crate) fn is_for(&self, fonts: &Rc<TerminalFonts>, font_size: Pixels) -> bool {
        Rc::ptr_eq(&self.fonts, fonts) && self.font_size == font_size
    }
}

pub struct LaidOutGrid {
    pub layout: PaneLayout,
    pub size: TerminalSize,
}

pub fn laid_out(
    font: &MeasuredFont,
    settings: &TerminalSettings,
    bounds: Bounds<Pixels>,
    scale: f32,
) -> LaidOutGrid {
    let face = FaceMetrics {
        advance: font.advance * scale,
        ascent: font.ascent * scale,
        descent: font.descent * scale,
    };
    let cell = CellMetrics::new(face, &settings.adjustments, scale);
    let insets = GridInsets {
        left: settings.padding_x.start,
        right: settings.padding_x.end,
        top: settings.padding_y.start,
        bottom: settings.padding_y.end,
    };
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    let size = grid_size(width, height, insets, cell);
    let balance = settings.padding_balance;
    let insets = balanced_insets((width, height), insets, cell, size, balance);
    let layout = PaneLayout {
        bounds,
        insets,
        cell,
        surface: surface_size(width, height, insets, cell),
    };
    LaidOutGrid { layout, size }
}

/// Where the font's lines go, and what its symbols are fitted to.
pub struct TextMetrics {
    pub lines: LineMetrics,
    pub(crate) symbols: SymbolMetrics,
}

pub fn text_metrics(
    cell: CellMetrics,
    font: &MeasuredFont,
    settings: &TerminalSettings,
    scale: f32,
    cx: &mut App,
) -> TextMetrics {
    let em = f32::from(font.font_size) * scale;
    TextMetrics {
        lines: LineMetrics::new(
            font_lines(&font.fonts.faces.regular, cx),
            em,
            font.x_height * scale,
            cell,
            &settings.adjustments,
        ),
        symbols: SymbolMetrics::new(cell, em, font.cap_height * scale, &settings.adjustments),
    }
}
