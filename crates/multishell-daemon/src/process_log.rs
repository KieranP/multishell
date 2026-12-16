//! What this process logged of itself: to its standard error as it comes, and
//! the newest kept for `multishell debug log`, since an app opened from the
//! desktop has a standard error no one reads.

use std::collections::VecDeque;
use std::fmt::Display;
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

const LINES_KEPT: usize = 1_000;

static KEPT: Mutex<KeptLines> = Mutex::new(KeptLines {
    lines: VecDeque::new(),
    next_sequence: 0,
});

struct KeptLines {
    lines: VecDeque<LoggedLine>,
    next_sequence: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoggedLine {
    /// Counts up from the first of the run, so one who follows the log can tell
    /// a new line from one that says the same.
    pub sequence: u64,
    pub at: SystemTime,
    pub text: String,
}

/// `doing` is what failed, as "saving the state file".
pub fn log_error(doing: &str, error: &dyn Display) {
    let text = format!("{doing}: {error}");
    eprintln!("multishell: {text}");
    let at = SystemTime::now();
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    kept.add(at, text);
}

impl KeptLines {
    fn add(&mut self, at: SystemTime, text: String) {
        if self.lines.len() == LINES_KEPT {
            self.lines.pop_front();
        }
        self.lines.push_back(LoggedLine {
            sequence: self.next_sequence,
            at,
            text,
        });
        self.next_sequence += 1;
    }
}

/// Those still kept, oldest first.
pub fn lines_logged_since(since: SystemTime) -> Vec<LoggedLine> {
    let kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    kept.lines
        .iter()
        .filter(|line| line.at >= since)
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_logged_error_is_kept_with_when_it_came() {
        let before = SystemTime::now();
        log_error("testing the process log", &"it was asked to");

        let logged = lines_logged_since(before);

        let line = logged
            .iter()
            .find(|line| line.text == "testing the process log: it was asked to")
            .unwrap();
        assert!(line.at >= before);
        assert!(!lines_logged_since(SystemTime::now()).contains(line));
    }

    #[test]
    fn the_oldest_lines_make_room_for_the_newest() {
        let mut kept = KeptLines {
            lines: VecDeque::new(),
            next_sequence: 0,
        };
        for number in 0..=LINES_KEPT {
            kept.add(SystemTime::UNIX_EPOCH, number.to_string());
        }
        assert_eq!(kept.lines.len(), LINES_KEPT);
        assert_eq!(kept.lines[0].text, "1");
        assert_eq!(kept.lines[0].sequence, 1);
    }
}
