#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MiddleClickAction {
    PrimaryPaste,
    ClipboardPaste,
    Ignore,
}

impl MiddleClickAction {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "primary-paste" => Some(Self::PrimaryPaste),
            "clipboard-paste" => Some(Self::ClipboardPaste),
            "ignore" => Some(Self::Ignore),
            _ => None,
        }
    }
}
