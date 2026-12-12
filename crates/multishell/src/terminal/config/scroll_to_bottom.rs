use super::value::parse_flags;

/// `scroll-to-bottom`: what brings a pane scrolled into its history back down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScrollToBottom {
    pub(crate) on_keystroke: bool,
    pub(crate) on_output: bool,
}

impl ScrollToBottom {
    pub(crate) fn parse(value: &str, current: Self) -> Option<Self> {
        let mut flags = [current.on_keystroke, current.on_output];
        parse_flags(value, &["keystroke", "output"], &mut flags)?;
        Some(Self {
            on_keystroke: flags[0],
            on_output: flags[1],
        })
    }
}

impl Default for ScrollToBottom {
    fn default() -> Self {
        Self {
            on_keystroke: true,
            on_output: false,
        }
    }
}
