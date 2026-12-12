#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RightClickAction {
    ContextMenu,
    Paste,
    Copy,
    CopyOrPaste,
    Ignore,
}

impl RightClickAction {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "context-menu" => Some(Self::ContextMenu),
            "paste" => Some(Self::Paste),
            "copy" => Some(Self::Copy),
            "copy-or-paste" => Some(Self::CopyOrPaste),
            "ignore" => Some(Self::Ignore),
            _ => None,
        }
    }
}
