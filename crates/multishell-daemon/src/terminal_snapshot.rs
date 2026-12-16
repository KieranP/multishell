//! A whole terminal as bytes, which a session sends an app that attaches: both
//! ends of the format. See Docs/design/terminals/reattaching.md.

use std::io::{self, Read, Write};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use libghostty_vt::Terminal;
use libghostty_vt::error::Error;
use libghostty_vt::fmt::{Extras, Format, Formatter};
use libghostty_vt::snapshot::Decoder;
use tokio::task::spawn_blocking;

use crate::client::SessionUpdate;
use crate::process_log::log_error;

/// What libghostty writes ahead of the first record: its name and a version.
const ENVELOPE_LENGTH: usize = 10;
/// A record's tag, its payload's length and a checksum over all of it.
const RECORD_HEADER_LENGTH: usize = 10;
const PAGE_HEADER_LENGTH: usize = 20;
const TERMINAL_TAG: u16 = 1;
const PAGE_TAG: u16 = 3;
const IMAGE_PIXELS_TAG: u16 = 9;
const ZLIB_FIRST_BYTE: u8 = 0x78;
/// Half the bytes of level 1 for twice its time; level 6 takes five times it.
const COMPRESSION_LEVEL: u32 = 3;

/// libghostty's own limit on an image command, the longest sequence it holds.
const LONGEST_UNFINISHED_SEQUENCE: usize = 65 * 1024 * 1024;
const LONGEST_SNAPSHOT: u64 = 256 * 1024 * 1024;
const MOST_MEMORY_CLAIMED: u64 = 1024 * 1024 * 1024;
/// A snapshot of more could pass the two limits above, and the app would refuse it whole.
pub(crate) const MOST_SCROLLBACK_BYTES: usize = 200_000_000;

#[derive(Debug, thiserror::Error)]
pub enum SnapshotError {
    #[error("the snapshot ends partway")]
    Cut,
    #[error("the snapshot claims more than {MOST_MEMORY_CLAIMED} bytes of memory")]
    ClaimsTooMuch,
    #[error("a page of the snapshot is not as wide as its terminal")]
    UnevenPages,
    #[error("the engine refused the snapshot: {0}")]
    Refused(#[from] Error),
}

/// Called before any output, or a snapshot taken partway through a sequence fails.
pub(crate) fn allow_snapshots_of(terminal: &mut Terminal<'_>) -> Result<(), Error> {
    terminal.set_continuation_max_bytes(LONGEST_UNFINISHED_SEQUENCE)?;
    Ok(())
}

/// Both screens, the scrollback, the modes and any sequence left unfinished.
/// Images keep their places and lose their pixels.
pub fn taken_of(terminal: &mut Terminal<'_>) -> Result<Vec<u8>, Error> {
    let mut records = RecordsWithoutPixels::default();
    terminal.encode_snapshot(&mut records)?;
    Ok(records.kept)
}

/// The bytes may come from another host, so what libghostty takes on their word
/// is checked first.
pub fn restored(snapshot: &[u8]) -> Result<Terminal<'static>, SnapshotError> {
    check_pages(snapshot)?;
    let mut decoder = Decoder::new_buf(snapshot)?;
    decoder.set_max_continuation_bytes(LONGEST_UNFINISHED_SEQUENCE)?;
    Ok(decoder.decode()?)
}

/// For a network between the two ends; `expanded` undoes it.
pub(crate) async fn compressed(snapshot: Vec<u8>) -> Vec<u8> {
    spawn_blocking(move || deflated(&snapshot).unwrap_or(snapshot))
        .await
        .unwrap_or_default()
}

/// As it was before `compressed`, or as it is where nothing compressed it.
/// Empty, which `restored` refuses, where it cannot be read.
pub(crate) async fn expanded(snapshot: Vec<u8>) -> Vec<u8> {
    if snapshot.first() != Some(&ZLIB_FIRST_BYTE) {
        return snapshot;
    }
    let inflating = spawn_blocking(move || inflated(&snapshot, LONGEST_SNAPSHOT));
    match inflating.await.map_err(io::Error::other).flatten() {
        Ok(whole) => whole,
        Err(error) => {
            log_error("expanding a terminal's snapshot", &error);
            Vec::new()
        }
    }
}

fn deflated(snapshot: &[u8]) -> io::Result<Vec<u8>> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::new(COMPRESSION_LEVEL));
    encoder.write_all(snapshot)?;
    encoder.finish()
}

fn inflated(compressed: &[u8], limit: u64) -> io::Result<Vec<u8>> {
    let mut whole = Vec::new();
    let length = ZlibDecoder::new(compressed)
        .take(limit + 1)
        .read_to_end(&mut whole)?;
    if length as u64 > limit {
        return Err(io::Error::other("it expands past the limit"));
    }
    Ok(whole)
}

struct RecordHeader {
    tag: u16,
    payload_length: usize,
}

impl RecordHeader {
    fn read([tag0, tag1, a, b, c, d, ..]: [u8; RECORD_HEADER_LENGTH]) -> RecordHeader {
        RecordHeader {
            tag: u16::from_le_bytes([tag0, tag1]),
            payload_length: u32::from_le_bytes([a, b, c, d]) as usize,
        }
    }
}

/// Holds an encoder's records back from a copy of every image's pixels.
struct RecordsWithoutPixels {
    kept: Vec<u8>,
    header: Vec<u8>,
    left_in_payload: usize,
    drops_payload: bool,
}

impl Default for RecordsWithoutPixels {
    fn default() -> Self {
        RecordsWithoutPixels {
            kept: Vec::new(),
            header: Vec::with_capacity(RECORD_HEADER_LENGTH),
            left_in_payload: ENVELOPE_LENGTH,
            drops_payload: false,
        }
    }
}

impl RecordsWithoutPixels {
    fn take_header(&mut self, piece: &[u8]) {
        self.header.extend_from_slice(piece);
        let Some(whole) = self.header.first_chunk() else {
            return;
        };
        let header = RecordHeader::read(*whole);
        self.left_in_payload = header.payload_length;
        self.drops_payload = header.tag == IMAGE_PIXELS_TAG;
        if !self.drops_payload {
            self.kept.extend_from_slice(&self.header);
        }
        self.header.clear();
    }

    fn take_payload(&mut self, piece: &[u8]) {
        self.left_in_payload -= piece.len();
        if !self.drops_payload {
            self.kept.extend_from_slice(piece);
        }
    }
}

impl Write for RecordsWithoutPixels {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut left = bytes;
        while !left.is_empty() {
            let is_header = self.left_in_payload == 0;
            let wanted = if is_header {
                RECORD_HEADER_LENGTH - self.header.len()
            } else {
                self.left_in_payload
            };
            let (piece, later) = left.split_at(wanted.min(left.len()));
            if is_header {
                self.take_header(piece);
            } else {
                self.take_payload(piece);
            }
            left = later;
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A page of few bytes may claim 4 GB, which libghostty allocates on its word,
/// and one of another width makes it write outside the page on a resize.
fn check_pages(snapshot: &[u8]) -> Result<(), SnapshotError> {
    let mut records = snapshot.get(ENVELOPE_LENGTH..).ok_or(SnapshotError::Cut)?;
    let mut claimed = 0;
    let mut terminal_columns = None;
    while let Some((header, rest)) = records.split_first_chunk() {
        let header = RecordHeader::read(*header);
        let (payload, later) = rest
            .split_at_checked(header.payload_length)
            .ok_or(SnapshotError::Cut)?;
        let columns = payload.first_chunk::<2>();
        if header.tag == TERMINAL_TAG {
            terminal_columns = columns;
        }
        if header.tag == PAGE_TAG {
            claimed += memory_a_page_claims(payload).ok_or(SnapshotError::Cut)?;
            if claimed > MOST_MEMORY_CLAIMED {
                return Err(SnapshotError::ClaimsTooMuch);
            }
            if columns != terminal_columns {
                return Err(SnapshotError::UnevenPages);
            }
        }
        records = later;
    }
    Ok(())
}

/// No less than libghostty would allocate, by its tables' entry sizes.
fn memory_a_page_claims(page: &[u8]) -> Option<u64> {
    const CELL: u64 = 8;
    const STYLE: u64 = 64;
    const CELLS_LINKED_BY_A_BYTE: u64 = 8;
    let header: &[u8; PAGE_HEADER_LENGTH] = page.first_chunk()?;
    let short = |at: usize| u64::from(u16::from_le_bytes([header[at], header[at + 1]]));
    let long = |at: usize| short(at) | (short(at + 2) << 16);
    let (columns, rows) = (short(0), short(2));
    let (styles, hyperlink_bytes) = (short(8), short(10));
    let (grapheme_bytes, string_bytes) = (long(12), long(16));
    Some(
        columns * rows * CELL
            + styles * STYLE
            + hyperlink_bytes * CELLS_LINKED_BY_A_BYTE
            + grapheme_bytes
            + string_bytes,
    )
}

impl SessionUpdate {
    /// What the session printed, as the test suites look for it: a snapshot's
    /// screen and history as VT text, or the output as it came.
    pub fn text_for_tests(&self) -> Option<String> {
        match self {
            SessionUpdate::Snapshot(snapshot) => {
                let text = restored(snapshot).and_then(|it| Ok(vt_text(&it)?));
                Some(text.unwrap_or_else(|error| error.to_string()))
            }
            SessionUpdate::Output(bytes) => Some(String::from_utf8_lossy(bytes).into_owned()),
            _ => None,
        }
    }
}

fn vt_text(terminal: &Terminal<'_>) -> Result<String, Error> {
    let mut formatter = Formatter::new(terminal)?;
    formatter
        .set_format(Format::Vt)?
        .set_trim(false)?
        .set_unwrap(false)?
        .set_extras(Extras::ALL.difference(Extras::PALETTE))?;
    Ok(String::from_utf8_lossy(&formatter.format_alloc(None)?).into_owned())
}

#[cfg(test)]
mod tests {
    use libghostty_vt::screen::Screen;

    use super::*;

    fn terminal() -> Terminal<'static> {
        let mut terminal = Terminal::new(20, 4).unwrap();
        allow_snapshots_of(&mut terminal).unwrap();
        terminal
    }

    fn with_history() -> Terminal<'static> {
        let mut terminal = terminal();
        for line in 1..=9 {
            terminal.vt_write(format!("line {line}\r\n").as_bytes());
        }
        terminal.vt_write(b"\x1b[1;31mred\x1b[0m $ ");
        terminal
    }

    fn lines(terminal: &Terminal<'_>) -> String {
        let mut formatter = Formatter::new(terminal).unwrap();
        formatter.set_format(Format::Plain).unwrap();
        String::from_utf8(formatter.format_alloc(None).unwrap().to_vec()).unwrap()
    }

    fn snapshot_of(mut terminal: Terminal<'static>) -> Vec<u8> {
        taken_of(&mut terminal).unwrap()
    }

    #[test]
    fn the_history_the_screen_and_the_cursor_come_back() {
        let mut original = with_history();
        let again = restored(&taken_of(&mut original).unwrap()).unwrap();
        assert_eq!(lines(&again), lines(&original));
        assert!(lines(&again).starts_with("line 1\n"));
        assert_eq!(again.cursor_x().unwrap(), original.cursor_x().unwrap());
        assert_eq!(again.cursor_y().unwrap(), original.cursor_y().unwrap());
    }

    #[test]
    fn the_main_screen_and_its_history_come_back_under_a_full_screen_program() {
        let mut original = with_history();
        original.vt_write(b"\x1b[?1049h\x1b[Hfull screen");
        let mut again = restored(&snapshot_of(original)).unwrap();
        assert_eq!(again.active_screen().unwrap(), Screen::Alternate);
        assert!(lines(&again).contains("full screen"));
        again.vt_write(b"\x1b[?1049l");
        assert_eq!(lines(&again), lines(&with_history()));
    }

    #[test]
    fn a_sequence_cut_by_the_snapshot_is_finished_by_the_output_after_it() {
        let mut original = terminal();
        original.vt_write(b"a\x1b[3");
        let mut again = restored(&snapshot_of(original)).unwrap();
        again.vt_write(b"1mb");
        assert_eq!(lines(&again).trim_end(), "ab");
    }

    #[test]
    fn an_images_pixels_are_left_out() {
        let pixels = [0x5a; 64 * 64 * 4];
        let mut original = terminal();
        original
            .set_kitty_image_storage_limit(Some(1 << 20))
            .unwrap();
        original.resize(20, 4, 8, 16).unwrap();
        original.vt_write(
            &[
                b"\x1b_Ga=T,f=32,s=64,v=64,i=7;".as_slice(),
                base64::Engine::encode(&base64::prelude::BASE64_STANDARD, pixels).as_bytes(),
                b"\x1b\\after",
            ]
            .concat(),
        );
        let mut whole = Vec::new();
        original.encode_snapshot(&mut whole).unwrap();
        let snapshot = snapshot_of(original);
        assert!(whole.len() > pixels.len());
        assert!(snapshot.len() + pixels.len() <= whole.len());
        assert!(lines(&restored(&snapshot).unwrap()).contains("after"));
    }

    #[test]
    fn a_snapshot_of_a_color_for_every_cell_takes_no_more_than_its_terminal_does() {
        let mut terminal = Terminal::new(200, 50).unwrap();
        allow_snapshots_of(&mut terminal).unwrap();
        terminal.set_scrollback_max_bytes(Some(4_000_000)).unwrap();
        for cell in 0..200_000_u32 {
            let [_, red, green, blue] = cell.to_be_bytes();
            let text = format!("\x1b[38;2;{red};{green};{blue};48;2;{blue};{red};{green}m\u{e9}");
            terminal.vt_write(text.as_bytes());
        }
        let held = terminal.memory_usage().unwrap().primary.resident_bytes;
        let snapshot = taken_of(&mut terminal).unwrap();
        assert!((snapshot.len() as u64) < held);
        assert!(restored(&snapshot).is_ok());
    }

    #[test]
    fn a_snapshot_cut_anywhere_is_refused() {
        let snapshot = snapshot_of(with_history());
        for length in 0..snapshot.len() {
            assert!(restored(&snapshot[..length]).is_err(), "cut at {length}");
        }
    }

    #[test]
    fn a_snapshot_altered_anywhere_is_refused() {
        let snapshot = snapshot_of(with_history());
        for at in 0..snapshot.len() {
            let mut altered = snapshot.clone();
            altered[at] ^= 0x10;
            assert!(restored(&altered).is_err(), "altered at {at}");
        }
    }

    fn first_page(snapshot: &[u8]) -> usize {
        let mut at = ENVELOPE_LENGTH;
        loop {
            let header = RecordHeader::read(*snapshot[at..].first_chunk().unwrap());
            at += RECORD_HEADER_LENGTH;
            if header.tag == PAGE_TAG {
                return at;
            }
            at += header.payload_length;
        }
    }

    #[test]
    fn a_page_of_another_width_than_its_terminal_is_refused() {
        let mut snapshot = snapshot_of(with_history());
        let page = first_page(&snapshot);
        snapshot[page] -= 1;
        assert!(matches!(
            restored(&snapshot),
            Err(SnapshotError::UnevenPages)
        ));
    }

    #[test]
    fn a_page_that_claims_gigabytes_is_refused_before_they_are_allocated() {
        let mut snapshot = snapshot_of(with_history());
        let page = first_page(&snapshot);
        snapshot[page + 12..page + 16].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(
            restored(&snapshot),
            Err(SnapshotError::ClaimsTooMuch)
        ));
    }

    #[tokio::test]
    async fn a_compressed_snapshot_is_smaller_and_expands_to_what_it_was() {
        let snapshot = snapshot_of(with_history());
        let small = compressed(snapshot.clone()).await;
        assert!(small.len() < snapshot.len());
        assert!(expanded(small).await == snapshot);
        assert!(expanded(snapshot.clone()).await == snapshot);
    }

    #[tokio::test]
    async fn a_compressed_snapshot_that_is_cut_expands_to_nothing() {
        let mut small = compressed(snapshot_of(with_history())).await;
        small.truncate(small.len() / 2);
        assert!(expanded(small).await.is_empty());
    }

    #[test]
    fn expanding_stops_at_the_limit() {
        let small = deflated(&[0; 100_000]).unwrap();
        assert!(inflated(&small, 99_999).is_err());
        assert_eq!(inflated(&small, 100_000).unwrap().len(), 100_000);
    }
}
