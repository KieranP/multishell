/// Where a finished selection is copied without asking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CopyOnSelect {
    None,
    Primary,
    Clipboard,
    Both,
}

impl CopyOnSelect {
    /// `true` and an empty value pick a selection clipboard without naming
    /// it; a Mac has none, so there they mean the clipboard and nothing.
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "none" | "false" => Some(Self::None),
            "" if cfg!(target_os = "macos") => Some(Self::None),
            "true" if cfg!(target_os = "macos") => Some(Self::Clipboard),
            "true" => Some(Self::Primary),
            "primary" => Some(Self::Primary),
            "clipboard" => Some(Self::Clipboard),
            "both" => Some(Self::Both),
            _ => None,
        }
    }

    pub(crate) fn platform_default() -> Self {
        if cfg!(target_os = "macos") {
            Self::None
        } else {
            Self::Primary
        }
    }

    #[expect(dead_code, reason = "copy on select is a later slice")]
    pub(crate) fn copies_to_clipboard(self) -> bool {
        matches!(self, Self::Clipboard | Self::Both)
    }

    #[expect(dead_code, reason = "copy on select is a later slice")]
    pub(crate) fn copies_to_primary(self) -> bool {
        matches!(self, Self::Primary | Self::Both)
    }
}
