use super::value::parse_flags;

/// `scroll-to-bottom`: what brings a pane scrolled into its history back down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScrollToBottom {
    pub on_keystroke: bool,
    pub on_output: bool,
}

impl ScrollToBottom {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        let defaults = Self::default();
        let mut flags = [defaults.on_keystroke, defaults.on_output];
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
