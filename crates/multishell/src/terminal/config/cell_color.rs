use libghostty_vt::color::Rgb;

/// `cursor-text` or `selection-foreground`: one colour, or one of the cell's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CellColor {
    Color(Rgb),
    CellForeground,
    CellBackground,
}

impl CellColor {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "cell-foreground" => Some(Self::CellForeground),
            "cell-background" => Some(Self::CellBackground),
            _ => Rgb::parse(value).ok().map(Self::Color),
        }
    }

    pub(crate) fn of_cell(self, foreground: Rgb, background: Rgb) -> Rgb {
        match self {
            Self::Color(color) => color,
            Self::CellForeground => foreground,
            Self::CellBackground => background,
        }
    }
}
