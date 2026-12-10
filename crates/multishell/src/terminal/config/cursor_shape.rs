use libghostty_vt::terminal::CursorStyle;

/// `cursor-style`: the cursor a pane draws until a program asks for another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CursorShape {
    Block,
    Bar,
    Underline,
    BlockHollow,
}

impl CursorShape {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "block" => Some(Self::Block),
            "bar" => Some(Self::Bar),
            "underline" => Some(Self::Underline),
            "block_hollow" => Some(Self::BlockHollow),
            _ => None,
        }
    }

    pub(crate) fn vt_style(self) -> CursorStyle {
        match self {
            Self::Block => CursorStyle::Block,
            Self::Bar => CursorStyle::Bar,
            Self::Underline => CursorStyle::Underline,
            Self::BlockHollow => CursorStyle::BlockHollow,
        }
    }
}
