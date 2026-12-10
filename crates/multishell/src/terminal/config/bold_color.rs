use libghostty_vt::color::Rgb;

/// `bold-color`: bold text in its bright palette colour, or in one colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BoldColor {
    Bright,
    Color(Rgb),
}

impl BoldColor {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        if value == "bright" {
            return Some(Self::Bright);
        }
        Rgb::parse(value).ok().map(Self::Color)
    }
}
