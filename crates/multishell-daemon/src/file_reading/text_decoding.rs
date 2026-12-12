//! How a file tab reads bytes as text: UTF-8, else the encoding a text editor
//! would guess, as the open rule admits any file typed as text.

/// git reads this much of a file's start for a zero byte to call it binary.
const BINARY_CHECKED_LENGTH: usize = 8000;

/// What a file's bytes were read as; git copies a file's bytes into its patch,
/// so the patch's lines are read the same way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextEncoding {
    Utf8,
    /// What Latin-1 files are in practice, every byte reading as a character.
    Windows1252,
}

impl TextEncoding {
    /// One line of a patch, a CRLF's `\r` dropped.
    pub(crate) fn decode_line(self, bytes: &[u8]) -> String {
        let line = bytes.strip_suffix(b"\r").unwrap_or(bytes);
        match self {
            TextEncoding::Utf8 => String::from_utf8_lossy(line).into_owned(),
            TextEncoding::Windows1252 => {
                let (text, _) = encoding_rs::WINDOWS_1252.decode_without_bom_handling(line);
                text.into_owned()
            }
        }
    }
}

/// The text and how it was read; `None` for bytes that are no text, a zero
/// byte where git looks for one, as git then calls the file binary.
pub(crate) fn decode(bytes: &[u8]) -> Option<(String, TextEncoding)> {
    if bytes[..bytes.len().min(BINARY_CHECKED_LENGTH)].contains(&0) {
        return None;
    }
    let without_mark = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    if let Ok(text) = std::str::from_utf8(without_mark) {
        return Some((text.to_owned(), TextEncoding::Utf8));
    }
    let (text, _) = encoding_rs::WINDOWS_1252.decode_without_bom_handling(bytes);
    Some((text.into_owned(), TextEncoding::Windows1252))
}

/// Valid UTF-8 with no zero byte, git's test and more. `is_cut` where the bytes
/// are a file's start, which may have stopped inside a character.
pub(crate) fn reads_as_text(bytes: &[u8], is_cut: bool) -> bool {
    if bytes.contains(&0) {
        return false;
    }
    let most_dropped = if is_cut { 3 } else { 0 };
    (0..=most_dropped).any(|dropped| {
        bytes.len() >= dropped && std::str::from_utf8(&bytes[..bytes.len() - dropped]).is_ok()
    })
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
    fn a_zero_byte_near_the_start_is_no_text() {
        assert_eq!(decode(b"a\0b"), None);
        assert_eq!(decode(b"\xff\xfea\0b\0"), None);
    }

    #[test]
    fn a_start_cut_inside_a_character_still_reads_as_text() {
        let cut = &"é".as_bytes()[..1];

        assert!(reads_as_text(cut, true));
        assert!(!reads_as_text(cut, false));
        assert!(!reads_as_text(b"PK\x03\x04\0", true));
    }
}
