//! A whole terminal as bytes, which a session sends an app that attaches: both
//! ends of the format. See docs/design/terminals/reattaching.md.

mod newest_pixels;

use std::io::Write;

use libghostty_vt::Terminal;
use libghostty_vt::error::Error;
#[cfg(any(test, feature = "test-support"))]
use libghostty_vt::fmt::{Extras, Format, Formatter};
use libghostty_vt::snapshot::Decoder;
use multishell_core::shared::terminal::DEFAULT_IMAGE_STORAGE_LIMIT;

use crate::blocking_work::on_blocking_thread;
#[cfg(any(test, feature = "test-support"))]
use crate::client::SessionUpdate;

use newest_pixels::NewestPixels;

/// What libghostty writes ahead of the first record: its name and a version.
const ENVELOPE_LENGTH: usize = 10;
/// A record's tag, its payload's length and a checksum over all of it.
const RECORD_HEADER_LENGTH: usize = 10;
const PAGE_HEADER_LENGTH: usize = 20;
const TERMINAL_TAG: u16 = 1;
const PAGE_TAG: u16 = 3;
/// Where the terminal's record says whether its program asked for clicks made with Shift.
const SHIFT_REQUEST_AT: usize = 36;

/// libghostty's own limit on an image command, the longest sequence it holds.
const LONGEST_UNFINISHED_SEQUENCE: usize = 65 * 1024 * 1024;
/// One 4K image and a few small ones.
const PIXELS_IN_A_SNAPSHOT: usize = 40_000_000;
/// No other pane of the host is answered while they cross: 6 s at 10 Mbit/s if none compress.
const PIXELS_ACROSS_SSH: usize = 8_000_000;
const MOST_MEMORY_CLAIMED: u64 = 1024 * 1024 * 1024;
/// A snapshot of more could pass the limit above or a frame's, and come back as nothing.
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
/// Every image keeps its place, and the newest their pixels.
pub fn taken_of(terminal: &mut Terminal<'_>) -> Result<Vec<u8>, Error> {
    let mut records = NewestPixels::up_to(PIXELS_IN_A_SNAPSHOT);
    terminal.encode_snapshot(&mut records)?;
    Ok(records.snapshot())
}

/// The bytes may come from another host, so what libghostty takes on their word
/// is checked first.
pub fn restored(snapshot: &[u8]) -> Result<Terminal<'static>, SnapshotError> {
    check_pages(snapshot)?;
    let mut decoder = Decoder::new_buf(snapshot)?;
    decoder.set_max_continuation_bytes(LONGEST_UNFINISHED_SEQUENCE)?;
    decoder.set_kitty_image_storage_limit(u64::from(DEFAULT_IMAGE_STORAGE_LIMIT))?;
    Ok(decoder.decode()?)
}

/// For a network between the two ends: every image keeps its place, and fewer their pixels.
pub(crate) async fn with_fewer_pixels(snapshot: Vec<u8>) -> Vec<u8> {
    if snapshot.len() <= PIXELS_ACROSS_SSH {
        return snapshot;
    }
    let trimming = on_blocking_thread(move || {
        let mut records = NewestPixels::up_to(PIXELS_ACROSS_SSH);
        match records.write_all(&snapshot) {
            Ok(()) => records.snapshot(),
            Err(_) => snapshot,
        }
    });
    trimming.await.unwrap_or_default()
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

/// Whether the program asked for clicks made with Shift or gave them up, which the engine
/// restores and its binding cannot read.
pub fn shift_request(snapshot: &[u8]) -> Option<bool> {
    let (header, rest) = snapshot.get(ENVELOPE_LENGTH..)?.split_first_chunk()?;
    if RecordHeader::read(*header).tag != TERMINAL_TAG {
        return None;
    }
    match rest.get(SHIFT_REQUEST_AT)? {
        1 => Some(false),
        2 => Some(true),
        _ => None,
    }
}

/// No less than libghostty would allocate, by its tables' entry sizes.
fn memory_a_page_claims(page: &[u8]) -> Option<u64> {
    const CELL: u64 = 8;
    const STYLE: u64 = 64;
    const CELLS_LINKED_BY_A_BYTE: u64 = 8;
    let header: &[u8; PAGE_HEADER_LENGTH] = page.first_chunk()?;
    let short = |at: usize| {
        let bytes = header.get(at..)?.first_chunk()?;
        Some(u64::from(u16::from_le_bytes(*bytes)))
    };
    let long = |at: usize| Some(short(at)? | (short(at + 2)? << 16));
    let (columns, rows) = (short(0)?, short(2)?);
    let (styles, hyperlink_bytes) = (short(8)?, short(10)?);
    let (grapheme_bytes, string_bytes) = (long(12)?, long(16)?);
    Some(
        columns * rows * CELL
            + styles * STYLE
            + hyperlink_bytes * CELLS_LINKED_BY_A_BYTE
            + grapheme_bytes
            + string_bytes,
    )
}

#[cfg(any(test, feature = "test-support"))]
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

#[cfg(any(test, feature = "test-support"))]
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
    fn a_snapshot_says_whether_the_program_asked_for_shift() {
        for (output, asked) in [
            ("", None),
            ("\x1b[>1s", Some(true)),
            ("\x1b[>1s\x1b[>0s", Some(false)),
        ] {
            let mut original = terminal();
            original.vt_write(output.as_bytes());
            assert_eq!(shift_request(&snapshot_of(original)), asked, "{output:?}");
        }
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
}
