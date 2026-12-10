/// Whether shift with a click goes to a program that reports the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MouseShiftCapture {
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

    /// libghostty does not say whether the program sent XTSHIFTESCAPE, so
    /// `true` and `false` act as the program never asked.
    #[expect(dead_code, reason = "mouse reporting to programs is a later slice")]
    pub(crate) fn shift_goes_to_program(self) -> bool {
        matches!(self, Self::True | Self::Always)
    }
}
