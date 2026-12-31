use std::ops::Range;

use libghostty_vt::color::Rgb;
use libghostty_vt::style::Underline;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CellWidth {
    Narrow,
    /// The first of a wide character's two cells, which draws it.
    Wide,
    /// The second of a wide character's cells, or the blank before a wide
    /// character wrapped to the next row; it draws only its background.
    Spacer,
}

/// A cell with its colours resolved: inverse, bold colour, selection and
/// minimum contrast already applied.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FrameCell {
    /// Where its grapheme sits in its row's text; empty for a blank cell.
    pub(crate) text: Range<u32>,
    pub(crate) foreground: Rgb,
    /// `None` is the pane's own background, left unpainted.
    pub(crate) background: Option<Rgb>,
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    pub(crate) faint: bool,
    pub(crate) underline: Underline,
    pub(crate) underline_color: Option<Rgb>,
    pub(crate) overline: bool,
    pub(crate) strikethrough: bool,
    pub(crate) width: CellWidth,
    /// Drawn in the selection's colours, which a match under it leaves alone.
    pub(crate) is_selected: bool,
    /// `background-opacity-cells` does not fade it, or the text on it would be lost.
    pub(crate) background_stays_solid: bool,
}

impl FrameCell {
    /// In no style, over the pane's own background.
    pub(crate) fn plain(text: Range<u32>, width: CellWidth, foreground: Rgb) -> FrameCell {
        FrameCell {
            text,
            foreground,
            background: None,
            bold: false,
            italic: false,
            faint: false,
            underline: Underline::None,
            underline_color: None,
            overline: false,
            strikethrough: false,
            width,
            is_selected: false,
            background_stays_solid: false,
        }
    }

    /// Two cells' text draws in one run when nothing but the characters differ.
    pub(crate) fn has_same_look(&self, other: &Self) -> bool {
        self.foreground == other.foreground
            && self.bold == other.bold
            && self.italic == other.italic
            && self.faint == other.faint
    }
}
