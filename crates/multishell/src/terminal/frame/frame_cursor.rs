use libghostty_vt::color::Rgb;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FrameCursorShape {
    Block,
    Bar,
    Underline,
    BlockHollow,
    Lock,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FrameCursor {
    pub(crate) column: u16,
    pub(crate) row: u16,
    pub(crate) shape: FrameCursorShape,
    pub(crate) blinks: bool,
    pub(crate) is_wide: bool,
    pub(crate) color: Rgb,
    /// The text under a block cursor, drawn in this.
    pub(crate) text_color: Rgb,
}
