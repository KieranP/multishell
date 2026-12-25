//! XTSHIFTESCAPE, `CSI > 1 s` or `CSI > 0 s`, by which a program asks for clicks made with Shift
//! or gives them up. libghostty keeps the answer, and its binding has no way to read it.

use std::sync::LazyLock;

use memchr::memmem::Finder;

use super::cut_sequence::cut_sequence;

/// What the program last asked, read through any cut in its output.
#[derive(Debug, Default)]
pub(super) struct ShiftRequest {
    asked: Option<bool>,
    cut: Vec<u8>,
}

static START: LazyLock<Finder<'static>> = LazyLock::new(|| Finder::new(b"\x1b[>"));
/// A full reset (RIS) forgets the request.
static RESET: LazyLock<Finder<'static>> = LazyLock::new(|| Finder::new(b"\x1bc"));

/// The answer in what follows a `START`.
fn answer_in(rest: &[u8]) -> Option<bool> {
    let end = rest.iter().position(|byte| !byte.is_ascii_digit())?;
    let (digits, [b's', ..]) = rest.split_at_checked(end)? else {
        return None;
    };
    match digits.iter().position(|&digit| digit != b'0') {
        None => Some(false),
        Some(at) => (digits.get(at..) == Some(b"1")).then_some(true),
    }
}

impl ShiftRequest {
    pub(super) fn as_restored(asked: Option<bool>) -> Self {
        Self {
            asked,
            cut: Vec::new(),
        }
    }

    pub(super) fn asked(&self) -> Option<bool> {
        self.asked
    }

    pub(super) fn read(&mut self, output: &[u8]) {
        if self.cut.is_empty() {
            self.read_whole(output);
        } else {
            let joined = [std::mem::take(&mut self.cut).as_slice(), output].concat();
            self.read_whole(&joined);
        }
    }

    fn read_whole(&mut self, text: &[u8]) {
        let answer = |at: usize| Some((at, answer_in(text.get(at + START.needle().len()..)?)?));
        let request = START.find_iter(text).filter_map(answer).last();
        let reset = RESET.find_iter(text).last();
        match (request, reset) {
            (Some((at, asked)), reset) if reset.is_none_or(|reset| reset < at) => {
                self.asked = Some(asked);
            }
            (_, Some(_)) => self.asked = None,
            _ => {}
        }
        // A reset's own start is the first byte of a request's.
        self.cut = cut_sequence(text, START.needle(), |digits| digits).to_vec();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked_after(parts: &[&str]) -> Option<bool> {
        let mut request = ShiftRequest::default();
        for part in parts {
            request.read(part.as_bytes());
        }
        request.asked()
    }

    #[test]
    fn a_program_asks_for_shift_with_1_and_gives_it_up_with_0_or_nothing() {
        assert_eq!(asked_after(&["text"]), None);
        assert_eq!(asked_after(&["a\x1b[>1sb"]), Some(true));
        assert_eq!(asked_after(&["\x1b[>1s", "\x1b[>0s"]), Some(false));
        assert_eq!(asked_after(&["\x1b[>1s\x1b[>s"]), Some(false));
    }

    #[test]
    fn other_sequences_and_other_numbers_ask_nothing() {
        for output in ["\x1b[>1u", "\x1b[>4;2m", "\x1b[>2s", "\x1b[>11s", "\x1b[1s"] {
            assert_eq!(asked_after(&[output]), None, "{output:?}");
        }
        assert_eq!(asked_after(&["\x1b[>1s\x1b[>4;2m"]), Some(true));
    }

    #[test]
    fn a_request_is_read_through_any_cut() {
        for output in ["\x1b[>1s", "ab\x1b[>1s"] {
            for at in 0..output.len() {
                let (first, second) = output.split_at(at);
                assert_eq!(asked_after(&[first, second]), Some(true), "cut at {at}");
            }
        }
        assert_eq!(asked_after(&["\x1b", "[", ">", "1", "s"]), Some(true));
        assert_eq!(asked_after(&["\x1b[>1", "u", "1s"]), None);
    }

    #[test]
    fn a_full_reset_forgets_the_request_made_before_it_alone() {
        assert_eq!(asked_after(&["\x1b[>1s\x1bc"]), None);
        assert_eq!(asked_after(&["\x1b[>1s\x1b", "c"]), None);
        assert_eq!(asked_after(&["\x1bc\x1b[>1s"]), Some(true));
    }
}
