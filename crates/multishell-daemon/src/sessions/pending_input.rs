//! What a session's program has yet to read: the user's keys and pastes, and its screen's answers.

use std::collections::VecDeque;

use super::screen::FORM_FEED;

/// The screen's answers held for a program that does not read them; past it, more are dropped.
const MOST_UNREAD_ANSWERS: usize = 1024 * 1024;

#[derive(Default)]
pub(super) struct PendingInput {
    bytes: VecDeque<u8>,
    /// The bytes of the screen's answers queued since `bytes` was last empty.
    unread_answers: usize,
}

impl PendingInput {
    pub(super) fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// As many as one write takes, in order.
    pub(super) fn next_piece(&self) -> &[u8] {
        self.bytes.as_slices().0
    }

    pub(super) fn note_taken(&mut self, count: usize) {
        self.bytes.drain(..count);
        if self.bytes.is_empty() {
            self.unread_answers = 0;
        }
    }

    pub(super) fn clear(&mut self) {
        self.note_taken(self.bytes.len());
    }

    /// `adds_line_feeds` is the program's linefeed mode, where Return sends both.
    pub(super) fn queue(&mut self, bytes: Vec<u8>, adds_line_feeds: bool) {
        if !adds_line_feeds {
            self.bytes.extend(bytes);
            return;
        }
        for byte in bytes {
            self.bytes.push_back(byte);
            if byte == b'\r' {
                self.bytes.push_back(b'\n');
            }
        }
    }

    /// A program that asks and never reads would otherwise fill the memory. Dropped whole, as
    /// part of one would read as keys.
    pub(super) fn queue_answers(&mut self, answers: Vec<u8>, adds_line_feeds: bool) {
        if self.unread_answers < MOST_UNREAD_ANSWERS {
            self.unread_answers += answers.len();
            self.queue(answers, adds_line_feeds);
        }
    }

    pub(super) fn queue_form_feed(&mut self) {
        self.bytes.push_back(FORM_FEED);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_a_program_never_reads_stop_piling_up_and_keys_are_still_kept() {
        let mut pending = PendingInput::default();
        let answers = vec![b'a'; MOST_UNREAD_ANSWERS / 4];

        for _ in 0..8 {
            pending.queue_answers(answers.clone(), false);
        }
        assert_eq!(pending.bytes.len(), MOST_UNREAD_ANSWERS);

        pending.queue(b"key".to_vec(), false);
        assert_eq!(pending.bytes.len(), MOST_UNREAD_ANSWERS + 3);
        pending.note_taken(MOST_UNREAD_ANSWERS + 3);
        pending.queue_answers(answers.clone(), false);
        assert_eq!(pending.bytes.len(), answers.len());
    }
}
