//! The fonts a pane draws in, and what was measured, drawn and shaped of them. Each is kept
//! between paints until the fonts, their size or the cell's size it was made for changes.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{Pixels, Window};

use super::cell_sprites::{CellSprites, SpriteMetrics};
use super::grid_geometry::CellMetrics;
use super::pane_layout::{MeasuredFont, TextMetrics};
use super::shaped_characters::ShapedCharacters;
use super::symbols::{FittedSymbols, SymbolMetrics};
use super::terminal_font::TerminalFonts;

pub struct PaneFonts {
    chosen: Rc<TerminalFonts>,
    measured: Option<MeasuredFont>,
    sprites: Option<Rc<RefCell<CellSprites>>>,
    symbols: Option<Rc<RefCell<FittedSymbols>>>,
    characters: Rc<RefCell<ShapedCharacters>>,
}

/// What one paint draws text and symbols from.
pub struct PaneGlyphs {
    pub(crate) fonts: Rc<TerminalFonts>,
    pub(crate) sprites: Rc<RefCell<CellSprites>>,
    pub(crate) symbols: Rc<RefCell<FittedSymbols>>,
    pub(crate) characters: Rc<RefCell<ShapedCharacters>>,
}

impl PaneFonts {
    pub fn new(chosen: Rc<TerminalFonts>) -> PaneFonts {
        PaneFonts {
            chosen,
            measured: None,
            sprites: None,
            symbols: None,
            characters: Rc::default(),
        }
    }

    pub fn chosen(&self) -> &Rc<TerminalFonts> {
        &self.chosen
    }

    pub fn change_to(&mut self, chosen: Rc<TerminalFonts>) {
        self.chosen = chosen;
    }

    /// `None` for a font that cannot be measured, asked again at the next draw.
    pub fn measured(&mut self, font_size: Pixels, window: &Window) -> Option<MeasuredFont> {
        let is_measured = self
            .measured
            .as_ref()
            .is_some_and(|font| font.is_for(&self.chosen, font_size));
        if !is_measured {
            self.measured = MeasuredFont::new(self.chosen.clone(), font_size, window);
        }
        self.measured.clone()
    }

    pub fn glyphs_at(&mut self, cell: CellMetrics, metrics: &TextMetrics) -> PaneGlyphs {
        PaneGlyphs {
            fonts: self.chosen.clone(),
            sprites: self.sprites_at(metrics.lines.sprites(cell)),
            symbols: self.symbols_at(metrics.symbols),
            characters: self.characters.clone(),
        }
    }

    fn sprites_at(&mut self, metrics: SpriteMetrics) -> Rc<RefCell<CellSprites>> {
        if let Some(sprites) = &self.sprites
            && sprites.borrow().metrics() == metrics
        {
            return sprites.clone();
        }
        let sprites = Rc::new(RefCell::new(CellSprites::new(metrics)));
        self.sprites = Some(sprites.clone());
        sprites
    }

    fn symbols_at(&mut self, metrics: SymbolMetrics) -> Rc<RefCell<FittedSymbols>> {
        if let Some(symbols) = &self.symbols
            && symbols.borrow().is_for(&self.chosen, metrics)
        {
            return symbols.clone();
        }
        let symbols = FittedSymbols::new(self.chosen.clone(), metrics);
        let symbols = Rc::new(RefCell::new(symbols));
        self.symbols = Some(symbols.clone());
        symbols
    }
}
