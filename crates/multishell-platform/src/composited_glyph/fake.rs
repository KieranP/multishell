use std::cell::Cell;
use std::rc::{Rc, Weak};

use gpui::{App, Global, Window};

use super::{GlyphMotion, PlacedGlyph};

type Shown = Cell<Option<PlacedGlyph>>;

#[derive(Default)]
struct Glyphs(Vec<Weak<Shown>>);

impl Global for Glyphs {}

pub struct CompositedGlyph(Rc<Shown>);

impl CompositedGlyph {
    pub fn new(_: GlyphMotion, _: &Window, cx: &mut App) -> Option<Self> {
        let shown = Rc::new(Shown::default());
        cx.default_global::<Glyphs>().0.push(Rc::downgrade(&shown));
        Some(Self(shown))
    }

    pub fn show(&self, glyph: PlacedGlyph, _: &Window) {
        self.0.set(Some(glyph));
    }

    pub fn hide(&self) {
        self.0.set(None);
    }
}

/// Where the compositor draws a glyph now, in no window's order.
pub fn composited_glyphs_for_test(cx: &App) -> Vec<PlacedGlyph> {
    cx.try_global::<Glyphs>().map_or_else(Vec::new, |glyphs| {
        glyphs
            .0
            .iter()
            .filter_map(|glyph| glyph.upgrade()?.get())
            .collect()
    })
}
