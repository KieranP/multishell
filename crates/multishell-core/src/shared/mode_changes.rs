//! Where output sets or resets one DEC private mode, which the library tells no one.

use std::sync::LazyLock;

use memchr::memmem::Finder;

const ESCAPE: u8 = 0x1b;

/// Reads through any cut in the output.
#[derive(Debug)]
pub struct ModeChangeReader {
    mode: u16,
    reading: Reading,
}

#[derive(Debug, Default)]
enum Reading {
    #[default]
    Text,
    Escape,
    Sequence,
    Modes(NamedModes),
}

#[derive(Debug, Default)]
struct NamedModes {
    number: u16,
    has_mode: bool,
}

/// Sought whole, as coloured output has an escape every few bytes and few of these.
static MODES_START: LazyLock<Finder<'static>> = LazyLock::new(|| Finder::new(b"\x1b[?"));

/// What text ending in the start of a sequence leaves to be read on from.
fn reading_after_text(text: &[u8]) -> Reading {
    match text {
        [.., ESCAPE] => Reading::Escape,
        [.., ESCAPE, b'['] => Reading::Sequence,
        _ => Reading::Text,
    }
}

impl NamedModes {
    fn with_digit(self, digit: u8) -> Self {
        let digit = u16::from(digit - b'0');
        NamedModes {
            number: self.number.saturating_mul(10).saturating_add(digit),
            ..self
        }
    }

    fn names(&self, mode: u16) -> bool {
        self.has_mode || self.number == mode
    }

    fn with_next(self, mode: u16) -> Self {
        NamedModes {
            number: 0,
            has_mode: self.names(mode),
        }
    }
}

impl ModeChangeReader {
    pub fn of(mode: u16) -> Self {
        ModeChangeReader {
            mode,
            reading: Reading::default(),
        }
    }

    /// The output through the `h` or `l` that next sets or resets the mode, and
    /// what follows it, which the next call is to be given.
    pub fn split_after_change<'output>(
        &mut self,
        output: &'output [u8],
    ) -> Option<(&'output [u8], &'output [u8])> {
        let mut at = 0;
        while let Some(&byte) = output.get(at) {
            self.reading = match (std::mem::take(&mut self.reading), byte) {
                (Reading::Text, _) => {
                    let text = output.get(at..)?;
                    let Some(found) = MODES_START.find(text) else {
                        self.reading = reading_after_text(text);
                        return None;
                    };
                    at += found + MODES_START.needle().len();
                    self.reading = Reading::Modes(NamedModes::default());
                    continue;
                }
                (_, ESCAPE) => Reading::Escape,
                (Reading::Escape, b'[') => Reading::Sequence,
                (Reading::Sequence, b'?') => Reading::Modes(NamedModes::default()),
                (Reading::Modes(modes), b'0'..=b'9') => Reading::Modes(modes.with_digit(byte)),
                (Reading::Modes(modes), b';') => Reading::Modes(modes.with_next(self.mode)),
                (Reading::Modes(modes), b'h' | b'l') if modes.names(self.mode) => {
                    return output.split_at_checked(at + 1);
                }
                _ => Reading::Text,
            };
            at += 1;
        }
        None
    }
}
