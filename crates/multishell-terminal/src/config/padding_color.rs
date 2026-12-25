/// `window-padding-color`: what the space round the grid is drawn in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PaddingColor {
    #[default]
    Background,
    /// The nearest cell's, but above and below only past a row coloured from end to end.
    Extend,
    ExtendAlways,
}

impl PaddingColor {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "background" => Some(Self::Background),
            "extend" => Some(Self::Extend),
            "extend-always" => Some(Self::ExtendAlways),
            _ => None,
        }
    }
}
