//! How a file tab reads bytes as text: UTF-8, else the encoding a text editor
//! would guess, as the open rule admits any file typed as text.

mod encoding_guess;

use encoding_guess::guessed_encoding;
use multishell_core::shared::text::bytes_without_byte_order_mark;
use multishell_git::is_binary;

/// What a file's bytes were read as; git copies a file's bytes into its patch,
/// so the patch's lines are read the same way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TextEncoding {
    Utf8,
    /// What Latin-1 files are in practice, every byte reading as a character.
    Windows1252,
    MacRoman,
    ShiftJis,
}

impl TextEncoding {
    /// One line of a patch, a CRLF's `\r` dropped.
    pub(super) fn decode_line(self, bytes: &[u8]) -> String {
        self.decode(bytes.strip_suffix(b"\r").unwrap_or(bytes))
    }

    fn decode(self, bytes: &[u8]) -> String {
        let encoding = match self {
            TextEncoding::Utf8 => return String::from_utf8_lossy(bytes).into_owned(),
            TextEncoding::Windows1252 => encoding_rs::WINDOWS_1252,
            TextEncoding::MacRoman => encoding_rs::MACINTOSH,
            TextEncoding::ShiftJis => encoding_rs::SHIFT_JIS,
        };
        let (text, _) = encoding.decode_without_bom_handling(bytes);
        text.into_owned()
    }
}

/// The text and how it was read; `None` for bytes that are no text, a zero
/// byte where git looks for one, as git then calls the file binary.
pub(super) fn decode(bytes: &[u8]) -> Option<(String, TextEncoding)> {
    if is_binary(bytes) {
        return None;
    }
    let without_mark = bytes_without_byte_order_mark(bytes);
    if let Ok(text) = std::str::from_utf8(without_mark) {
        return Some((text.to_owned(), TextEncoding::Utf8));
    }
    let encoding = guessed_encoding(bytes);
    Some((encoding.decode(bytes), encoding))
}

/// Valid UTF-8 with no zero byte, git's test and more. `is_cut` where the bytes
/// are a file's start, which may have stopped inside a character.
pub(super) fn reads_as_text(bytes: &[u8], is_cut: bool) -> bool {
    if bytes.contains(&0) {
        return false;
    }
    let most_dropped = if is_cut { 3 } else { 0 };
    (0..=most_dropped).any(|dropped| {
        let kept = bytes.len().checked_sub(dropped);
        kept.and_then(|kept| bytes.get(..kept))
            .is_some_and(|kept| std::str::from_utf8(kept).is_ok())
    })
}

/// The formats a tab draws whose header is text, for pixels that hold no control character.
const PICTURES_HEADED_BY_TEXT: [&[u8]; 6] = [b"P4", b"P5", b"P6", b"PF", b"Pf", b"#?"];

/// Text in an encoding before UTF-8, under a picture's name: a picture's own bytes hold
/// control characters no text does.
pub(super) fn reads_as_older_text(start: &[u8]) -> bool {
    let is_picture = |it: &&[u8]| start.starts_with(it);
    let is_in_text = |byte: &u8| *byte >= b' ' || matches!(byte, b'\t' | b'\n' | b'\r' | 0x0c);
    !PICTURES_HEADED_BY_TEXT.iter().any(is_picture) && start.iter().all(is_in_text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_reads_as_it_is_and_latin1_as_a_text_editor_would_read_it() {
        assert_eq!(
            decode("café\n".as_bytes()),
            Some(("café\n".to_owned(), TextEncoding::Utf8))
        );
        assert_eq!(
            decode(b"caf\xe9\n"),
            Some(("café\n".to_owned(), TextEncoding::Windows1252))
        );
    }

    #[test]
    fn text_in_shift_jis_or_macroman_reads_as_it_was_written() {
        for (bytes, expected) in [
            (&b"\x93\xfa\x96{\x8c\xea\n"[..], "日本語\n"),
            (b"caf\x8e\n", "café\n"),
        ] {
            assert_eq!(decode(bytes).unwrap().0, expected);
        }
    }

    #[test]
    fn a_zero_byte_near_the_start_is_no_text() {
        assert_eq!(decode(b"a\0b"), None);
        assert_eq!(decode(b"\xff\xfea\0b\0"), None);
    }

    #[test]
    fn older_text_is_told_from_a_picture() {
        assert!(reads_as_older_text(b"caf\xe9\r\n\tau lait"));
        for picture in [
            &b"GIF89a\x10\x20\x01\x01"[..],
            b"\xff\xd8\xff\xe0\x10JFIF",
            b"P6\n1 1\n255\n\xff\xff\xff",
            b"#?RADIANCE\n\xff",
        ] {
            assert!(!reads_as_older_text(picture), "{picture:?}");
        }
    }

    #[test]
    fn a_start_cut_inside_a_character_still_reads_as_text() {
        let cut = &"é".as_bytes()[..1];

        assert!(reads_as_text(cut, true));
        assert!(!reads_as_text(cut, false));
        assert!(!reads_as_text(b"PK\x03\x04\0", true));
    }
}
