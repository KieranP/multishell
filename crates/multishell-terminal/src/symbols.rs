//! Icons and other symbols, fitted to their cells and found in the embedded
//! fonts where no chosen one has them. docs/design/terminals/drawing.md says how.

mod emoji_place;
mod fit_rule;
mod font_files;
mod glyph_outline;
mod nerd_font_rules;

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{Font, FontId, GlyphId, SharedString};
use multishell_ui::fonts::EMBEDDED_FAMILY;

use self::fit_rule::{FitRule, GlyphBox};
use self::glyph_outline::{FaceData, FaceGlyph, GlyphOutline};
use self::nerd_font_rules::nerd_font_rule;
use super::cell_sprites::Sprite;
use super::frame::{CellWidth, FrameRow};
use super::terminal_font::{
    EMBEDDED_SYMBOLS, TerminalFont, TerminalFonts, embedded_face, is_emoji_by_default,
};

pub(crate) use emoji_place::{EmojiBox, EmojiPlace};
pub(crate) use fit_rule::SymbolMetrics;
pub(crate) use font_files::{SymbolFontFiles, read_symbol_fonts};

/// Follows a character a program wants drawn as text, not as an emoji.
const TEXT_SELECTOR: char = '\u{fe0e}';

/// A symbol as a cell shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct SymbolCell {
    character: char,
    /// How many cells it may cover.
    cells: u8,
    is_bold: bool,
    is_italic: bool,
    is_asked_for_as_text: bool,
}

impl SymbolCell {
    /// `text` being what the cell at `index` of `row` shows. `None` for all but
    /// a lone symbol: one joined by another character is left to the font.
    pub(crate) fn new(text: &str, row: &FrameRow, index: usize) -> Option<SymbolCell> {
        let mut characters = text.chars();
        let character = characters.next().filter(|it| has_fit_rule(*it))?;
        let cell = row.cells.get(index)?;
        let is_asked_for_as_text = characters.as_str().starts_with(TEXT_SELECTOR);
        if is_asked_for_as_text {
            characters.next();
        }
        characters.next().is_none().then(|| SymbolCell {
            character,
            cells: cells_free(row, index, character),
            is_bold: cell.bold,
            is_italic: cell.italic,
            is_asked_for_as_text,
        })
    }
}

/// Ghostty's `isSymbol`: the private use areas, where icons are, and the blocks
/// of arrows, dingbats, enclosed letters and pictographs.
fn is_symbol(character: char) -> bool {
    matches!(
        u32::from(character),
        0x2190..=0x21ff
            | 0x2460..=0x24ff
            | 0x2600..=0x27bf
            | 0xe000..=0xf8ff
            | 0x1f100..=0x1f1ff
            | 0x1f300..=0x1f64f
            | 0x1f680..=0x1f6ff
            | 0xf0000..=0xffffd
            | 0x100000..=0x10fffd
    )
}

/// The rest are those `nerd_font_rule` has outside the blocks of symbols.
fn has_fit_rule(character: char) -> bool {
    is_symbol(character) || matches!(character, '\u{23fb}'..='\u{23fe}' | '\u{2b58}')
}

fn fit_rule(character: char) -> FitRule {
    nerd_font_rule(character).unwrap_or(FitRule::FIT)
}

/// Ghostty's `constraintWidth`: a symbol may run over a blank after it, unless
/// one before it does not, so that icons in a row are of one size.
pub(crate) fn cells_free(row: &FrameRow, index: usize, character: char) -> u8 {
    let first_character = |index: usize| {
        let cell = row.cells.get(index)?;
        row.cell_text(cell).chars().next()
    };
    let cell = row.cells.get(index);
    if cell.is_some_and(|it| it.width == CellWidth::Wide) {
        return 2;
    }
    let is_last = index + 1 >= row.cells.len();
    if !is_symbol(character) || is_last {
        return 1;
    }
    let is_powerline = |it: char| ('\u{e0b0}'..='\u{e0d7}').contains(&it);
    let before = index.checked_sub(1).and_then(first_character);
    if before.is_some_and(|it| is_symbol(it) && !is_powerline(it)) {
        return 1;
    }
    match first_character(index + 1) {
        None | Some(' ' | '\u{2002}') => 2,
        Some(_) => 1,
    }
}

/// Whether the cell's character runs on over the blank after it.
pub(crate) fn runs_into_next(row: &FrameRow, index: usize) -> bool {
    let Some(cell) = row.cells.get(index) else {
        return false;
    };
    let character = row.cell_text(cell).chars().next();
    cell.width == CellWidth::Narrow && character.is_some_and(|it| cells_free(row, index, it) > 1)
}

/// An emoji as a cell shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct EmojiCell {
    pub(crate) font: FontId,
    pub(crate) glyph: GlyphId,
    /// How many cells it may cover.
    pub(crate) cells: u8,
}

const PASSWORD_LOCK: char = '\u{f023}';

/// The symbols a pane has shown in its fonts and at its cell size, each
/// measured and drawn once.
pub(crate) struct FittedSymbols {
    fonts: Rc<TerminalFonts>,
    metrics: SymbolMetrics,
    reads_done: usize,
    /// `None` for one the font draws as it should be.
    drawn: HashMap<SymbolCell, Option<Sprite>>,
    /// `None` for one to draw as any other text.
    emoji: HashMap<EmojiCell, Option<EmojiPlace>>,
    /// Fonts whose files are still to be asked for.
    unread_fonts: Vec<TerminalFont>,
}

impl FittedSymbols {
    pub(crate) fn new(fonts: Rc<TerminalFonts>, metrics: SymbolMetrics) -> FittedSymbols {
        FittedSymbols {
            fonts,
            metrics,
            reads_done: 0,
            drawn: HashMap::new(),
            emoji: HashMap::new(),
            unread_fonts: Vec::new(),
        }
    }

    #[inline]
    pub(crate) fn is_for(&self, fonts: &Rc<TerminalFonts>, metrics: SymbolMetrics) -> bool {
        Rc::ptr_eq(&self.fonts, fonts) && self.metrics == metrics
    }

    pub(crate) fn take_unread_fonts(&mut self) -> Vec<TerminalFont> {
        std::mem::take(&mut self.unread_fonts)
    }

    /// `measured` is asked once of each emoji.
    pub(crate) fn emoji_place(
        &mut self,
        emoji: EmojiCell,
        measured: impl FnOnce() -> Option<EmojiBox>,
    ) -> Option<EmojiPlace> {
        let metrics = &self.metrics;
        let place = || Some(measured()?.placed(metrics, emoji.cells));
        *self.emoji.entry(emoji).or_insert_with(place)
    }

    /// `None` for a symbol to draw as any other text. `is_in_font` says whether
    /// GPUI finds a character in a font, asked of one whose file is not read.
    pub(crate) fn sprite(
        &mut self,
        symbol: SymbolCell,
        files: &SymbolFontFiles,
        is_in_font: impl Fn(&Font, char) -> bool,
    ) -> Option<&Sprite> {
        if self.reads_done != files.reads_done() {
            self.reads_done = files.reads_done();
            self.drawn.clear();
        }
        if !self.drawn.contains_key(&symbol) {
            let sprite = self.fitted(symbol, files, is_in_font);
            self.drawn.insert(symbol, sprite);
        }
        self.drawn.get(&symbol)?.as_ref()
    }

    fn fitted(
        &mut self,
        symbol: SymbolCell,
        files: &SymbolFontFiles,
        is_in_font: impl Fn(&Font, char) -> bool,
    ) -> Option<Sprite> {
        let fonts = self.fonts.clone();
        let character = symbol.character;
        let primary = fonts.faces.of(symbol.is_bold, symbol.is_italic);
        let mapped = fonts.mapped(character.encode_utf8(&mut [0; 4]));
        let fallbacks = primary
            .font
            .fallbacks
            .iter()
            .flat_map(|it| it.fallback_list());
        let fallbacks: Vec<TerminalFont> = fallbacks
            .map(|family| TerminalFont {
                font: Font {
                    family: family.clone().into(),
                    fallbacks: None,
                    ..primary.font.clone()
                },
                weight_in_file: primary.weight_in_file,
            })
            .collect();
        let named = mapped.into_iter().chain([primary]);
        let named_count = named.clone().count();
        for (index, font) in named.chain(&fallbacks).enumerate() {
            let Some(face) = files.face(font) else {
                if !files.is_asked_for(font) {
                    self.unread_fonts.push(font.clone());
                }
                // Never asked of a fallback: GPUI refuses a font with no `m`, as
                // icon fonts are, and panics where no other stands in for it.
                if index < named_count && is_in_font(&font.font, character) {
                    return None;
                }
                continue;
            };
            match face.glyph(character) {
                FaceGlyph::Missing => {}
                FaceGlyph::NotAnOutline => return None,
                FaceGlyph::Outline(outline) => {
                    let unfitted = self.unfitted(&outline);
                    let place = self.place(symbol, unfitted);
                    let is_as_the_font_has_it = std::ptr::eq(font, primary)
                        && is_same_place(place, unfitted, self.metrics.glyph_inset);
                    let source = format!(
                        "{}/{}/{:?}",
                        font.font.family, font.weight_in_file.0, font.font.style
                    );
                    return (!is_as_the_font_has_it)
                        .then(|| self.drawn_at(place, &outline, symbol, &source));
                }
            }
        }
        self.embedded(symbol, &primary.font)
    }

    /// A character that is an emoji by default is left to the system's emoji.
    fn embedded(&self, symbol: SymbolCell, primary: &Font) -> Option<Sprite> {
        if is_emoji_by_default(symbol.character) && !symbol.is_asked_for_as_text {
            return None;
        }
        [
            (
                EMBEDDED_FAMILY,
                embedded_face(primary.weight, primary.style),
            ),
            ("Symbols Nerd Font", EMBEDDED_SYMBOLS),
        ]
        .into_iter()
        .find_map(|(source, file)| {
            let face = FaceData { file, index: 0 };
            let FaceGlyph::Outline(outline) = face.glyph(symbol.character) else {
                return None;
            };
            let place = self.place(symbol, self.unfitted(&outline));
            let source = format!("{source}/{}/{:?}", primary.weight.0, primary.style);
            Some(self.drawn_at(place, &outline, symbol, &source))
        })
    }

    /// The cursor of a password prompt, which Ghostty keeps at its font's size and lets run past
    /// its cell.
    pub(crate) fn password_lock(&self) -> Option<Sprite> {
        let symbol = SymbolCell {
            character: PASSWORD_LOCK,
            cells: 1,
            is_bold: false,
            is_italic: false,
            is_asked_for_as_text: false,
        };
        let face = FaceData {
            file: EMBEDDED_SYMBOLS,
            index: 0,
        };
        let FaceGlyph::Outline(outline) = face.glyph(PASSWORD_LOCK) else {
            return None;
        };
        Some(self.drawn_at(self.unfitted(&outline), &outline, symbol, "password lock"))
    }

    fn unfitted(&self, outline: &GlyphOutline) -> GlyphBox {
        outline.unfitted(self.metrics.em, self.metrics.baseline)
    }

    fn place(&self, symbol: SymbolCell, unfitted: GlyphBox) -> GlyphBox {
        fit_rule(symbol.character).fitted(unfitted, &self.metrics, symbol.cells)
    }

    fn drawn_at(
        &self,
        place: GlyphBox,
        outline: &GlyphOutline,
        symbol: SymbolCell,
        source: &str,
    ) -> Sprite {
        let GlyphBox {
            left,
            bottom,
            width,
            height,
        } = place;
        let cell_height = self.metrics.cell_height;
        let name = format!(
            "symbol/{source}/{:x}/{cell_height}/{left:.3},{bottom:.3}/{width:.3}x{height:.3}",
            u32::from(symbol.character),
        );
        Sprite {
            name: SharedString::from(name),
            drawing: outline.drawn(place, cell_height),
        }
    }
}

/// Within a tenth of a pixel, which no one can see and rounding makes.
fn is_same_place(place: GlyphBox, unfitted: GlyphBox, glyph_inset: f64) -> bool {
    [
        (place.left, unfitted.left + glyph_inset),
        (place.bottom, unfitted.bottom),
        (place.width, unfitted.width),
        (place.height, unfitted.height),
    ]
    .iter()
    .all(|(placed, own)| (placed - own).abs() < 0.1)
}

#[cfg(test)]
mod tests;
