/// Whether shift with a click goes to a program that reports the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseShiftCapture {
    False,
    True,
    Always,
    Never,
}

impl MouseShiftCapture {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "false" => Some(Self::False),
            "true" => Some(Self::True),
            "always" => Some(Self::Always),
            "never" => Some(Self::Never),
            _ => None,
        }
    }

    /// `true` and `false` hold until the program asks (XTSHIFTESCAPE), as in Ghostty.
    pub(crate) fn shift_goes_to_program(self, program_asks: Option<bool>) -> bool {
        match self {
            Self::Never => false,
            Self::Always => true,
            Self::True => program_asks.unwrap_or(true),
            Self::False => program_asks.unwrap_or(false),
        }
    }
}
