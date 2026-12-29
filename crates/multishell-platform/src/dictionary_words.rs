//! The words of a text written without spaces, which only a dictionary finds.

use std::ops::Range;

/// In order, marks and spaces between them left out. `None` where the system has no dictionary
/// to ask, as on Linux.
#[cfg(target_os = "macos")]
pub fn dictionary_words(text: &str) -> Option<Vec<Range<usize>>> {
    use std::cell::RefCell;
    use std::rc::Rc;

    use block2::RcBlock;
    use objc2_foundation::{NSRange, NSString, NSStringEnumerationOptions};

    let found = Rc::new(RefCell::new(Vec::new()));
    let words = found.clone();
    let note_word = RcBlock::new(move |_, word: NSRange, _, _| {
        words.borrow_mut().push(word);
    });
    let string = NSString::from_str(text);
    string.enumerateSubstringsInRange_options_usingBlock(
        NSRange::new(0, string.length()),
        NSStringEnumerationOptions::ByWords | NSStringEnumerationOptions::SubstringNotRequired,
        &note_word,
    );
    let mut offsets = OffsetsFromUtf16::new(text);
    let words = found
        .take()
        .into_iter()
        .map(|word| offsets.at(word.location)..offsets.at(word.location + word.length))
        .collect();
    Some(words)
}

#[cfg(not(target_os = "macos"))]
pub fn dictionary_words(_: &str) -> Option<Vec<Range<usize>>> {
    None
}

/// Asked in order, so a text is gone over once.
#[cfg(target_os = "macos")]
struct OffsetsFromUtf16<'a> {
    rest: std::str::Chars<'a>,
    units: usize,
    offset: usize,
}

#[cfg(target_os = "macos")]
impl OffsetsFromUtf16<'_> {
    fn new(text: &str) -> OffsetsFromUtf16<'_> {
        OffsetsFromUtf16 {
            rest: text.chars(),
            units: 0,
            offset: 0,
        }
    }

    fn at(&mut self, units: usize) -> usize {
        while self.units < units
            && let Some(character) = self.rest.next()
        {
            self.units += character.len_utf16();
            self.offset += character.len_utf8();
        }
        self.offset
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn words_come_as_byte_ranges_past_marks_and_characters_of_two_utf16_units() {
        let text = "😀勉強、北京";

        let words: Vec<&str> = dictionary_words(text)
            .unwrap()
            .into_iter()
            .map(|word| &text[word])
            .filter(|word| *word != "😀")
            .collect();

        assert_eq!(words, ["勉強", "北京"]);
    }

    #[test]
    fn an_empty_text_has_no_words() {
        assert_eq!(dictionary_words(""), Some(Vec::new()));
    }
}
