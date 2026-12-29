//! Names in the order Finder lists them: case aside, `é` beside `e`, `a_b` before `a.b`, and
//! `Theme 2` before `Theme 10`.

use std::cmp::Ordering;
use std::iter::{Peekable, once};

use unicode_normalization::UnicodeNormalization;

/// Foundation's order in English, listed as Linux has no safe call that answers it.
const MARKS_IN_ORDER: &str = " _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";

/// Accents decide only between names that are the same without them.
pub(crate) fn finder_order(a: &str, b: &str) -> Ordering {
    if a.is_ascii() && b.is_ascii() {
        return letter_order(lowercase_ascii(a), lowercase_ascii(b));
    }
    letter_order(plain_letters(a), plain_letters(b)).then_with(|| {
        let accented = |name| lowercase_letters(name).filter(|it| !it.is_ascii_digit());
        accented(a).cmp(accented(b))
    })
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    ListedMark(usize),
    OtherMark(char),
    DigitOrLetter(char),
}

fn place(character: char) -> Place {
    if character.is_alphanumeric() {
        return Place::DigitOrLetter(character);
    }
    MARKS_IN_ORDER
        .find(character)
        .map_or(Place::OtherMark(character), Place::ListedMark)
}

fn lowercase_ascii(name: &str) -> impl Iterator<Item = char> {
    name.chars().map(|letter| letter.to_ascii_lowercase())
}

fn lowercase_letters(name: &str) -> impl Iterator<Item = char> {
    name.nfc().flat_map(char::to_lowercase)
}

fn plain_letters(name: &str) -> impl Iterator<Item = char> {
    lowercase_letters(name)
        .filter(|letter| !is_accent(*letter))
        .flat_map(|letter| plain_letter(letter).into_iter().flatten())
}

fn is_accent(character: char) -> bool {
    matches!(character, '\u{300}'..='\u{36F}')
}

/// Finder sorts the first seven with these letters, which Unicode does not
/// decompose, and й as a letter of its own, which Unicode does.
fn plain_letter(letter: char) -> [Option<char>; 2] {
    match letter {
        'æ' => [Some('a'), Some('e')],
        'œ' => [Some('o'), Some('e')],
        'ß' => [Some('s'), Some('s')],
        'đ' | 'ð' => [Some('d'), None],
        'ł' => [Some('l'), None],
        'ø' => [Some('o'), None],
        'й' => [Some(letter), None],
        _ => {
            let mut parts = once(letter).nfd();
            let base = parts.next().filter(|_| parts.all(is_accent));
            [base.or(Some(letter)), None]
        }
    }
}

fn letter_order(a: impl Iterator<Item = char>, b: impl Iterator<Item = char>) -> Ordering {
    let (mut a, mut b) = (a.peekable(), b.peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let order = number_order(&digits(&mut a), &digits(&mut b));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                let order = place(x).cmp(&place(y));
                if order != Ordering::Equal {
                    return order;
                }
                a.next();
                b.next();
            }
        }
    }
}

fn digits(chars: &mut Peekable<impl Iterator<Item = char>>) -> String {
    let mut run = String::new();
    while let Some(digit) = chars.next_if(char::is_ascii_digit) {
        run.push(digit);
    }
    run
}

/// By value, however many zeros lead, without parsing a run too long for any
/// integer type.
fn number_order(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.trim_start_matches('0'), b.trim_start_matches('0'));
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_is_ignored_and_runs_of_digits_compare_by_value() {
        assert_eq!(finder_order("feat-2", "feat-10"), Ordering::Less);
        assert_eq!(finder_order("Fix", "fix"), Ordering::Equal);
        assert_eq!(finder_order("alpha", "Beta"), Ordering::Less);
        assert_eq!(finder_order("v007", "v7"), Ordering::Equal);
        assert_eq!(finder_order("a", "ab"), Ordering::Less);
    }

    #[test]
    fn punctuation_sorts_before_digits_and_letters_in_finders_own_order() {
        let ordered = [
            "a b", "a_b", "a-b", "a,b", "a;b", "a:b", "a!b", "a?b", "a.b", "a'b", "a\"b", "a(b",
            "a)b", "a[b", "a]b", "a{b", "a}b", "a@b", "a*b", "a/b", "a\\b", "a&b", "a#b", "a%b",
            "a`b", "a^b", "a+b", "a<b", "a=b", "a>b", "a|b", "a~b", "a$b", "a€b", "a1", "ab",
        ];
        for pair in ordered.windows(2) {
            assert_eq!(finder_order(pair[0], pair[1]), Ordering::Less, "{pair:?}");
        }
        assert_eq!(finder_order("server_test.go", "server.go"), Ordering::Less);
        assert_eq!(finder_order("é_z", "e.a"), Ordering::Less);
    }

    #[test]
    fn an_accented_letter_sorts_beside_its_plain_one_and_after_it_in_the_same_name() {
        let ordered = [
            "ea",
            "éa",
            "e\u{301}b",
            "Eb2",
            "éb10",
            "f",
            "ob",
            "øc",
            "resume",
            "resumé",
            "résumé",
            "resumes",
            "z",
            "и",
            "й",
            "к",
        ];
        for pair in ordered.windows(2) {
            assert_eq!(finder_order(pair[0], pair[1]), Ordering::Less, "{pair:?}");
            assert_eq!(finder_order(pair[1], pair[0]), Ordering::Greater);
        }
        assert_eq!(finder_order("Fuß.md", "Fuz.md"), Ordering::Less);
        assert_eq!(finder_order("Fusr.md", "Fuß.md"), Ordering::Less);
        assert_eq!(finder_order("STRAẞE", "straße"), Ordering::Equal);
        assert_eq!(finder_order("É", "é"), Ordering::Equal);
        assert_eq!(finder_order("é", "e\u{301}"), Ordering::Equal);
    }
}
