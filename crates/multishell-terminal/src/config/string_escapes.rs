//! The escapes of a Zig string literal, which Ghostty reads some of its values
//! with. `None` for one Ghostty refuses.

use std::str::Chars;

use super::value::hex_number;

enum Escaped {
    /// `\xNN`, one byte in a run of bytes and one character in a run of those.
    Byte(u8),
    Character(char),
}

/// As Ghostty reads `text:` and its kin.
pub(super) fn unescaped_bytes(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        match read_escape(character, &mut characters)? {
            Escaped::Byte(byte) => bytes.push(byte),
            Escaped::Character(character) => {
                let mut buffer = [0; 4];
                bytes.extend_from_slice(character.encode_utf8(&mut buffer).as_bytes());
            }
        }
    }
    Some(bytes)
}

/// As Ghostty reads `selection-word-chars`.
pub(super) fn unescaped_characters(text: &str) -> Option<Vec<char>> {
    let mut unescaped = Vec::new();
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        unescaped.push(match read_escape(character, &mut characters)? {
            Escaped::Byte(byte) => char::from(byte),
            Escaped::Character(character) => character,
        });
    }
    Some(unescaped)
}

/// `first` as it is, or what it and the characters after it spell.
fn read_escape(first: char, rest: &mut Chars<'_>) -> Option<Escaped> {
    if first != '\\' {
        return Some(Escaped::Character(first));
    }
    Some(match rest.next()? {
        'n' => Escaped::Character('\n'),
        'r' => Escaped::Character('\r'),
        't' => Escaped::Character('\t'),
        quoted @ ('\\' | '\'' | '"') => Escaped::Character(quoted),
        'x' => {
            let (digits, after) = rest.as_str().split_at_checked(2)?;
            *rest = after.chars();
            Escaped::Byte(u8::try_from(hex_number(digits)?).ok()?)
        }
        'u' => {
            let (digits, after) = rest.as_str().strip_prefix('{')?.split_once('}')?;
            *rest = after.chars();
            Escaped::Character(char::from_u32(hex_number(digits)?)?)
        }
        _ => return None,
    })
}
