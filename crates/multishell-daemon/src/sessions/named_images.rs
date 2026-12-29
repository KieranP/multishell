//! The images a program names by a file or shared memory, in the Kitty protocol: read here and
//! passed on as contents, so the app's terminal has them too.

mod contents;

use std::sync::LazyLock;
use std::time::Duration;

use base64::Engine;
use base64::alphabet;
use base64::engine::DecodePaddingMode;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD};
use memchr::memmem::Finder;
use multishell_core::shared::terminal::TerminalRules;

use contents::Contents;

use crate::blocking_work::on_blocking_thread;

const START: &[u8] = b"\x1b_G";
/// Sought whole, as coloured output has an escape every few bytes and few of these.
static START_FINDER: LazyLock<Finder<'static>> = LazyLock::new(|| Finder::new(START));
const END: &[u8] = b"\x1b\\";
const ESCAPE: u8 = 0x1b;
/// Over twice what every key with its longest value takes.
const LONGEST_KEYS: usize = 1024;
/// A path of 4096 bytes in base64, and the keys before it.
const LONGEST_COMMAND: usize = LONGEST_KEYS + 5500;
/// Of contents in one command; in base64 it makes 64 KiB, what one read of a pty takes.
const CONTENTS_IN_ONE_COMMAND: usize = 48 * 1024;
/// A folder on a drive that has gone can hold a read up for ever.
const PATIENCE: Duration = Duration::from_secs(5);

/// Programs leave the padding out or put it in.
const PATH_ENCODING: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// Finds the commands in a program's output, which may come in any pieces.
#[derive(Debug, Default)]
pub(super) struct NamedImages {
    /// What may yet turn out to be such a command.
    held: Vec<u8>,
    are_read: bool,
    storage_limit: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum OutputPiece {
    AsWritten(Vec<u8>),
    NamedImage(NamedImage),
}

impl NamedImages {
    pub(super) fn set_rules(&mut self, rules: &TerminalRules) {
        self.storage_limit = rules.image_storage_limit.into();
        self.are_read = rules.reads_named_images && self.storage_limit > 0;
    }

    pub(super) fn storage_limit(&self) -> u64 {
        self.storage_limit
    }

    /// Output that names no image comes back as it was given, as nearly all of it does.
    pub(super) fn split(&mut self, output: Vec<u8>) -> Vec<OutputPiece> {
        let mut waiting = output;
        if !self.held.is_empty() {
            self.held.extend_from_slice(&waiting);
            waiting = std::mem::take(&mut self.held);
        }
        let mut pieces = Vec::new();
        let mut searched = 0;
        while self.are_read
            && let Some(unsearched) = waiting.get(searched..)
            && let Some(found) = next_start(unsearched)
        {
            let start = searched + found;
            let (_, from_start) = unsearched.split_at(found);
            match Sighting::at_start_of(from_start) {
                Sighting::Other => searched = start + 1,
                Sighting::Unfinished => {
                    self.held = waiting.split_off(start);
                    break;
                }
                Sighting::Named(image, length) => {
                    let after = waiting.split_off(start + length);
                    waiting.truncate(start);
                    push_as_written(&mut pieces, std::mem::replace(&mut waiting, after));
                    pieces.push(OutputPiece::NamedImage(image));
                    searched = 0;
                }
            }
        }
        push_as_written(&mut pieces, waiting);
        pieces
    }

    /// What is left of a command its program never finished.
    pub(super) fn take_held(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.held)
    }
}

/// Where a command starts, or where its first bytes end the output.
fn next_start(output: &[u8]) -> Option<usize> {
    START_FINDER.find(output).or_else(|| {
        let longest_cut = output.len().min(START.len() - 1);
        (1..=longest_cut)
            .rev()
            .map(|length| output.len() - length)
            .find(|&at| output.get(at..).is_some_and(|end| START.starts_with(end)))
    })
}

fn push_as_written(pieces: &mut Vec<OutputPiece>, output: Vec<u8>) {
    if !output.is_empty() {
        pieces.push(OutputPiece::AsWritten(output));
    }
}

enum Sighting {
    Other,
    Unfinished,
    Named(NamedImage, usize),
}

impl Sighting {
    fn at_start_of(output: &[u8]) -> Sighting {
        let Some(rest) = output.strip_prefix(START) else {
            return if START.starts_with(output) {
                Sighting::Unfinished
            } else {
                Sighting::Other
            };
        };
        let keys_end = rest.iter().position(|byte| matches!(*byte, b';' | ESCAPE));
        let Some(keys_end) = keys_end else {
            return Self::unfinished_within(rest.len(), LONGEST_KEYS);
        };
        let (keys, after_keys) = rest.split_at(keys_end);
        let Some(keys) = NamedKeys::parse(keys) else {
            return Sighting::Other;
        };
        let Some(payload) = after_keys.strip_prefix(b";") else {
            return Sighting::Other;
        };
        let Some(length) = payload.iter().position(|byte| *byte == ESCAPE) else {
            return Self::unfinished_within(rest.len(), LONGEST_COMMAND);
        };
        let (name, end) = payload.split_at(length);
        if !end.starts_with(END) {
            return if END.starts_with(end) {
                Sighting::Unfinished
            } else {
                Sighting::Other
            };
        }
        let Ok(name) = PATH_ENCODING.decode(name) else {
            return Sighting::Other;
        };
        let whole = START.len() + keys_end + 1 + length + END.len();
        Sighting::Named(NamedImage { keys, name }, whole)
    }

    fn unfinished_within(length: usize, longest: usize) -> Sighting {
        if length > longest {
            Sighting::Other
        } else {
            Sighting::Unfinished
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Medium {
    File,
    /// Deleted once it has been read.
    TemporaryFile,
    SharedMemory,
}

/// The keys of a command that names its image.
#[derive(Clone, Debug, PartialEq, Eq)]
struct NamedKeys {
    medium: Medium,
    /// In the file, where the image starts.
    offset: u64,
    /// `None` for all that follows the offset.
    length: Option<u64>,
    is_animation_frame: bool,
    /// All the others, which a command with the contents in it keeps.
    others: Vec<(char, String)>,
}

impl NamedKeys {
    fn parse(keys: &[u8]) -> Option<NamedKeys> {
        let mut medium = None;
        let mut offset = 0;
        let mut length = 0;
        let mut action = "t";
        let mut others = Vec::new();
        for pair in std::str::from_utf8(keys).ok()?.split(',') {
            let (key, value) = pair.split_once('=')?;
            match key {
                "t" => medium = Some(value),
                "O" => offset = value.parse().ok()?,
                "S" => length = value.parse().ok()?,
                // Says that more of the contents follow, which none do.
                "m" => {}
                _ => {
                    if key == "a" {
                        action = value;
                    }
                    let mut letters = key.chars();
                    others.push((letters.next()?, value.to_owned()));
                    if letters.next().is_some() {
                        return None;
                    }
                }
            }
        }
        if !matches!(action, "t" | "T" | "q" | "f") {
            return None;
        }
        Some(NamedKeys {
            medium: match medium? {
                "f" => Medium::File,
                "t" => Medium::TemporaryFile,
                "s" => Medium::SharedMemory,
                _ => return None,
            },
            offset,
            length: (length > 0).then_some(length),
            is_animation_frame: action == "f",
            others,
        })
    }
}

/// Whether the key says how the contents are laid out.
fn is_of_layout(key: char) -> bool {
    matches!(key, 'f' | 's' | 'v' | 'o')
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct NamedImage {
    keys: NamedKeys,
    /// A path, or shared memory's name.
    name: Vec<u8>,
}

impl NamedImage {
    /// With nothing in it where it could not be read, which the terminal
    /// refuses in words the program gets.
    pub(super) async fn read(self, storage_limit: u64) -> ImageInCommands {
        let keys = self.keys.clone();
        let reading =
            on_blocking_thread(move || contents::read(&self.keys, &self.name, storage_limit));
        let contents = match tokio::time::timeout(PATIENCE, reading).await {
            Ok(Ok(contents)) => contents,
            Ok(Err(_)) | Err(_) => None,
        };
        ImageInCommands::new(keys, contents.unwrap_or_default())
    }
}

/// The commands that send an image's contents, one after another.
#[derive(Debug)]
pub(super) struct ImageInCommands {
    first_keys: String,
    later_keys: &'static str,
    contents: Vec<u8>,
    sent: usize,
    is_done: bool,
}

impl ImageInCommands {
    fn new(keys: NamedKeys, contents: Contents) -> ImageInCommands {
        let is_decoded = contents.layout.is_some();
        let kept = keys.others.into_iter();
        let first_keys = kept
            .filter(|(key, _)| !(is_decoded && is_of_layout(*key)))
            .map(|(key, value)| format!("{key}={value}"))
            .chain(contents.layout)
            .collect::<Vec<_>>()
            .join(",");
        ImageInCommands {
            first_keys,
            later_keys: if keys.is_animation_frame { "a=f" } else { "" },
            contents: contents.bytes,
            sent: 0,
            is_done: false,
        }
    }
}

impl Iterator for ImageInCommands {
    type Item = Vec<u8>;

    fn next(&mut self) -> Option<Vec<u8>> {
        if self.is_done {
            return None;
        }
        let keys = if self.sent == 0 {
            self.first_keys.as_str()
        } else {
            self.later_keys
        };
        let rest = self.contents.get(self.sent..).unwrap_or_default();
        let sent_now = rest.get(..CONTENTS_IN_ONE_COMMAND).unwrap_or(rest);
        self.is_done = sent_now.len() == rest.len();
        self.sent += sent_now.len();
        let comma = if keys.is_empty() { "" } else { "," };
        let more = u8::from(!self.is_done);
        let encoded = STANDARD.encode(sent_now);
        Some(format!("\x1b_G{keys}{comma}m={more};{encoded}\x1b\\").into_bytes())
    }
}

#[cfg(test)]
mod tests;
