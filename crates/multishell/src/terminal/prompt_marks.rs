//! What a shell's prompt marks (OSC 133) say of clicks, read off the program's
//! output beside libghostty, whose interface leaves it out.

/// How a shell moves its cursor to a click at its prompt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PromptClicks {
    #[default]
    Unsupported,
    /// `cl=`: by an arrow key for each character passed.
    ByArrows,
    /// `click_events=1`: told the cell of the screen clicked.
    ByCell,
    /// `click_events=2`: told the cell, its row counted from the prompt's.
    ByCellFromPrompt,
}

#[derive(Debug, Default)]
pub(crate) struct PromptMarks {
    clicks: PromptClicks,
    is_taking_command: bool,
    reading: Reading,
}

#[derive(Debug, Default)]
enum Reading {
    #[default]
    Text,
    Escape,
    Command(Vec<u8>),
    /// An escape inside a command, which ends it if a backslash follows.
    CommandEscape(Vec<u8>),
}

const PREFIX: &[u8] = b"133;";
/// Past a mark's letter and the options read here; a command line sent with
/// one can be any length.
const READ_LIMIT: usize = 256;
const ESCAPE: u8 = 0x1b;
const BELL: u8 = 0x07;

impl PromptMarks {
    pub(crate) fn clicks(&self) -> PromptClicks {
        self.clicks
    }

    /// The text printed now is the command being typed.
    pub(crate) fn is_taking_command(&self) -> bool {
        self.is_taking_command
    }

    pub(crate) fn read(&mut self, mut output: &[u8]) {
        while let Some((&byte, rest)) = output.split_first() {
            output = rest;
            self.reading = match std::mem::take(&mut self.reading) {
                Reading::Text => {
                    if byte != ESCAPE {
                        let next = output.iter().position(|it| *it == ESCAPE);
                        let Some(next) = next else {
                            return;
                        };
                        output = output.get(next + 1..).unwrap_or_default();
                    }
                    Reading::Escape
                }
                Reading::Escape if byte == b']' => Reading::Command(Vec::new()),
                Reading::Escape if byte == ESCAPE => Reading::Escape,
                Reading::Escape => Reading::Text,
                Reading::Command(read) if byte == BELL => self.take(&read),
                Reading::Command(read) if byte == ESCAPE => Reading::CommandEscape(read),
                Reading::Command(mut read) => {
                    if read.len() < READ_LIMIT {
                        read.push(byte);
                    }
                    Reading::Command(read)
                }
                Reading::CommandEscape(read) if byte == b'\\' => self.take(&read),
                Reading::CommandEscape(_) if byte == b']' => Reading::Command(Vec::new()),
                Reading::CommandEscape(_) => Reading::Text,
            };
        }
    }

    fn take(&mut self, command: &[u8]) -> Reading {
        let mut parts = command
            .strip_prefix(PREFIX)
            .unwrap_or_default()
            .split(|byte| *byte == b';');
        match parts.next() {
            Some(b"A" | b"N") => {
                self.is_taking_command = false;
                let options: Vec<&[u8]> = parts.collect();
                self.clicks = clicks_asked_for(&options).unwrap_or(self.clicks);
            }
            Some(b"B" | b"I") => self.is_taking_command = true,
            Some(b"P" | b"C" | b"D") => self.is_taking_command = false,
            _ => {}
        }
        Reading::Text
    }
}

/// `None` keeps what an earlier prompt asked for, as Ghostty does.
fn clicks_asked_for(options: &[&[u8]]) -> Option<PromptClicks> {
    if options.contains(&b"click_events=1".as_slice()) {
        return Some(PromptClicks::ByCell);
    }
    if options.contains(&b"click_events=2".as_slice()) {
        return Some(PromptClicks::ByCellFromPrompt);
    }
    let ways: [&[u8]; 4] = [b"cl=line", b"cl=m", b"cl=v", b"cl=w"];
    let by_arrows = options.iter().any(|option| ways.contains(option));
    by_arrows.then_some(PromptClicks::ByArrows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(output: &[u8]) -> PromptMarks {
        let mut marks = PromptMarks::default();
        marks.read(output);
        marks
    }

    #[test]
    fn a_shell_taking_clicks_itself_is_told_before_arrows_are_tried() {
        let both = read(b"\x1b]133;A;cl=m;click_events=1\x07");
        assert_eq!(both.clicks(), PromptClicks::ByCell);
        let off = read(b"\x1b]133;A;cl=m;click_events=0\x07");
        assert_eq!(off.clicks(), PromptClicks::ByArrows);
    }

    #[test]
    fn each_mark_says_whether_a_command_is_being_typed() {
        let mut marks = read(b"\x1b]133;A;cl=line\x07$ ");
        assert!(!marks.is_taking_command());
        marks.read(b"\x1b]133;B\x1b\\");
        assert!(marks.is_taking_command());
        marks.read(b"ls\x1b]133;C;cmdline=ls\x07");
        assert!(!marks.is_taking_command());
        assert_eq!(marks.clicks(), PromptClicks::ByArrows);
    }

    #[test]
    fn other_sequences_and_marks_cut_short_are_read_past() {
        let marks = read(b"\x1b[1mhi\x1b]2;133;B\x07\x1b]133;\x1b[0m\x1b]133;A;cl=w\x07");
        assert_eq!(marks.clicks(), PromptClicks::ByArrows);
        assert!(!marks.is_taking_command());
    }

    #[test]
    fn a_mark_read_a_byte_at_a_time_is_the_same_mark() {
        let mut marks = PromptMarks::default();
        for byte in b"\x1b]133;A;click_events=2\x1b\\\x1b]133;B\x07" {
            marks.read(&[*byte]);
        }
        assert_eq!(marks.clicks(), PromptClicks::ByCellFromPrompt);
        assert!(marks.is_taking_command());
    }
}
