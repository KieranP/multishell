//! The order an agent's hook settings are saved in: as macOS's `JSONSerialization`
//! sorts keys, comparing text as for a person.

use std::cmp::Ordering;
use std::iter::Peekable;

/// How far a fullwidth form is past its ASCII one: U+FF01 is `!`, U+0021.
const FULLWIDTH_OFFSET: u32 = 0xFEE0;

/// `NSForcedOrderingSearch` breaks a tie between two spellings by bytes.
pub(super) fn serialization_order(left: &str, right: &str) -> Ordering {
    folded_numeric_order(left, right).then_with(|| left.cmp(right))
}

/// Foundation's `NSNumericSearch`, `NSCaseInsensitiveSearch` and `NSWidthInsensitiveSearch`.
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

    #[test]
    fn keys_ignore_case_and_width_and_read_numbers_by_value() {
        let mut keys = ["Stop", "enabled", "a10", "a9", "Ｂ"];
        keys.sort_by(|a, b| serialization_order(a, b));
        assert_eq!(keys, ["a9", "a10", "Ｂ", "enabled", "Stop"]);
    }

    #[test]
    fn two_spellings_of_one_key_go_by_their_bytes() {
        let mut keys = ["stop", "a01", "Stop", "a1"];
        keys.sort_by(|a, b| serialization_order(a, b));
        assert_eq!(keys, ["a01", "a1", "Stop", "stop"]);
    }
}
