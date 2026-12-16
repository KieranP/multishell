//! What this process logged of itself: to its standard error as it comes, and
//! the newest kept for `multishell debug log`, since an app opened from the
//! desktop has a standard error no one reads.

use std::collections::VecDeque;
use std::fmt::Display;
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

const LINES_KEPT: usize = 1_000;

static LINES: Mutex<VecDeque<LoggedLine>> = Mutex::new(VecDeque::new());

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoggedLine {
    pub at: SystemTime,
    pub text: String,
}

/// `doing` is what failed, as "saving the state file".
pub fn log_error(doing: &str, error: &dyn Display) {
    let text = format!("{doing}: {error}");
    eprintln!("multishell: {text}");
    let at = SystemTime::now();
    let mut lines = LINES.lock().unwrap_or_else(PoisonError::into_inner);
    keep(&mut lines, LoggedLine { at, text });
}

fn keep(lines: &mut VecDeque<LoggedLine>, line: LoggedLine) {
    if lines.len() == LINES_KEPT {
        lines.pop_front();
    }
    lines.push_back(line);
}

/// Those still kept, oldest first.
pub fn lines_logged_since(since: SystemTime) -> Vec<LoggedLine> {
    let lines = LINES.lock().unwrap_or_else(PoisonError::into_inner);
    lines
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
        let mut lines = VecDeque::new();
        for number in 0..=LINES_KEPT {
            keep(
                &mut lines,
                LoggedLine {
                    at: SystemTime::UNIX_EPOCH,
                    text: number.to_string(),
                },
            );
        }
        assert_eq!(lines.len(), LINES_KEPT);
        assert_eq!(lines[0].text, "1");
    }
}
