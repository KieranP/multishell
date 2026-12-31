use libghostty_vt::color::Rgb;

use crate::grid_geometry::GridCell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameCursorShape {
    Block,
    Bar,
    Underline,
    BlockHollow,
    Lock,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameCursor {
    pub(crate) cell: GridCell,
    pub shape: FrameCursorShape,
    pub blinks: bool,
    pub(crate) is_wide: bool,
    pub(crate) color: Rgb,
    /// The text under a block cursor, drawn in this.
    pub(crate) text_color: Rgb,
}

/// Ghostty's `renderer/cursor.zig` order: a pane without the keyboard
/// always shows its hollow cursor, and only a blinking one goes dark.
pub fn shows_cursor(is_focused: bool, blinks: bool, is_lit: bool) -> bool {
    !is_focused || !blinks || is_lit
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_blinking_cursor_in_a_pane_with_the_keyboard_goes_dark() {
        assert!(!shows_cursor(true, true, false));
        assert!(shows_cursor(true, true, true));
        assert!(shows_cursor(true, false, false));
        assert!(shows_cursor(false, true, false));
    }
}
