/// `window-padding-balance`: where the space left over by whole cells goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PaddingBalance {
    /// Right and below.
    #[default]
    Unbalanced,
    /// On both sides, but with no more above than the sides could have.
    Balanced,
    Equal,
}

impl PaddingBalance {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "false" => Some(Self::Unbalanced),
            "true" => Some(Self::Balanced),
            "equal" => Some(Self::Equal),
            _ => None,
        }
    }
}

/// `window-padding-color`: what the space round the grid is drawn in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PaddingColor {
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
