/// Whether a program may read or write the clipboard through OSC 52 or 5522.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClipboardAccess {
    Allow,
    Deny,
    /// A pane cannot ask, so this is refused unasked.
    Ask,
}

impl ClipboardAccess {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "allow" => Some(Self::Allow),
            "deny" => Some(Self::Deny),
            "ask" => Some(Self::Ask),
            _ => None,
        }
    }

    #[expect(
        dead_code,
        reason = "programs reach the clipboard through OSC 52, a later slice"
    )]
    pub(crate) fn is_allowed(self) -> bool {
        self == Self::Allow
    }
}
