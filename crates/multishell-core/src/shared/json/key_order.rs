//! The orders `.sortedKeys` gave an object's keys: `JSONEncoder` by bytes,
//! `JSONSerialization` as Foundation compares text for a person.

use std::cmp::Ordering;
use std::iter::Peekable;

/// Where fullwidth forms start, U+FF01 being `!` at U+0021.
const FULLWIDTH_OFFSET: u32 = 0xFEE0;

#[derive(Clone, Copy)]
pub(super) enum KeyOrder {
    Bytes,
    Serialization,
}

impl KeyOrder {
    pub(super) fn compare(self, left: &str, right: &str) -> Ordering {
        match self {
            KeyOrder::Bytes => left.cmp(right),
            // `.forcedOrdering` breaks a tie between two spellings by bytes.
            KeyOrder::Serialization => {
                folded_numeric_order(left, right).then_with(|| left.cmp(right))
            }
        }
    }
}

/// Foundation's `.numeric`, `.caseInsensitive` and `.widthInsensitive`.
fn folded_numeric_order(left: &str, right: &str) -> Ordering {
    let mut left = folded(left).peekable();
    let mut right = folded(right).peekable();
    loop {
        let (Some(&next_left), Some(&next_right)) = (left.peek(), right.peek()) else {
            return left.peek().is_some().cmp(&right.peek().is_some());
        };
        let ordering = if next_left.is_ascii_digit() && next_right.is_ascii_digit() {
            let (left_digits, right_digits) = (digit_run(&mut left), digit_run(&mut right));
            left_digits
                .len()
                .cmp(&right_digits.len())
                .then_with(|| left_digits.cmp(&right_digits))
        } else {
            left.next();
            right.next();
            next_left.cmp(&next_right)
        };
        if ordering != Ordering::Equal {
            return ordering;
        }
    }
}

fn folded(text: &str) -> impl Iterator<Item = char> + '_ {
    text.chars().map(narrowed).flat_map(char::to_lowercase)
}

fn narrowed(character: char) -> char {
    match character {
        '\u{FF01}'..='\u{FF5E}' => {
            char::from_u32(character as u32 - FULLWIDTH_OFFSET).unwrap_or(character)
        }
        '\u{3000}' => ' ',
        other => other,
    }
}

/// The run's digits without leading zeros, so its length orders by value.
fn digit_run(characters: &mut Peekable<impl Iterator<Item = char>>) -> String {
    let mut digits = String::new();
    while let Some(digit) = characters.next_if(char::is_ascii_digit) {
        if !(digits.is_empty() && digit == '0') {
            digits.push(digit);
        }
    }
    digits
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(order: KeyOrder, keys: &[&str]) -> Vec<String> {
        let mut keys: Vec<String> = keys.iter().map(|it| (*it).to_owned()).collect();
        keys.sort_by(|a, b| order.compare(a, b));
        keys
    }

    #[test]
    fn serialization_order_ignores_case_and_width_and_reads_numbers_by_value() {
        assert_eq!(
            sorted(
                KeyOrder::Serialization,
                &["Stop", "enabled", "a10", "a9", "Ｂ"]
            ),
            ["a9", "a10", "Ｂ", "enabled", "Stop"]
        );
    }

    #[test]
    fn byte_order_puts_capitals_first_and_reads_digits_as_text() {
        assert_eq!(
            sorted(KeyOrder::Bytes, &["enabled", "Stop", "a9", "a10"]),
            ["Stop", "a10", "a9", "enabled"]
        );
    }
}
