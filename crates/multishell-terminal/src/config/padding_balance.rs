/// `window-padding-balance`: where the space left over by whole cells goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PaddingBalance {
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
