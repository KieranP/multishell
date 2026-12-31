//! What this process logged of itself: to its standard error as it comes, and the newest kept for
//! `multishell debug log`, since an app opened from the desktop has a standard error no one reads.

use std::collections::VecDeque;
use std::fmt::Display;
use std::io::{self, Write as _};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

const LINES_KEPT: usize = 1_000;

static KEPT: Mutex<KeptLines> = Mutex::new(KeptLines::none());

struct KeptLines {
    lines: VecDeque<LoggedLine>,
    /// Apart, as a busy agent's many reports would push every other line out.
    program_reports: VecDeque<LoggedLine>,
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
    log_line(format!("{doing}: {error}"));
}

/// What is no failure of the app's, as a line of the user's config it left out.
pub fn log_line(text: String) {
    // `eprintln!` panics once the terminal the app was started from has closed.
    let _unheard = writeln!(io::stderr().lock(), "multishell: {text}");
    let at = SystemTime::now();
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    kept.add(at, text);
}

/// What a program in a terminal said of itself, kept off the standard error.
pub fn log_program_report(text: String) {
    let at = SystemTime::now();
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    kept.add_program_report(at, text);
}

impl KeptLines {
    const fn none() -> KeptLines {
        KeptLines {
            lines: VecDeque::new(),
            program_reports: VecDeque::new(),
            next_sequence: 0,
        }
    }

    fn add(&mut self, at: SystemTime, text: String) {
        let line = self.numbered(at, text);
        keep_newest(&mut self.lines, line);
    }

    fn add_program_report(&mut self, at: SystemTime, text: String) {
        let report = self.numbered(at, text);
        keep_newest(&mut self.program_reports, report);
    }

    fn numbered(&mut self, at: SystemTime, text: String) -> LoggedLine {
        let sequence = self.next_sequence;
        self.next_sequence += 1;
        LoggedLine { sequence, at, text }
    }

    fn since(&self, since: SystemTime) -> Vec<LoggedLine> {
        let every = self.lines.iter().chain(&self.program_reports);
        let mut lines: Vec<LoggedLine> = every.filter(|line| line.at >= since).cloned().collect();
        lines.sort_by_key(|line| line.sequence);
        lines
    }
}

fn keep_newest(lines: &mut VecDeque<LoggedLine>, line: LoggedLine) {
    if lines.len() == LINES_KEPT {
        lines.pop_front();
    }
    lines.push_back(line);
}

/// Those still kept, oldest first.
pub fn lines_logged_since(since: SystemTime) -> Vec<LoggedLine> {
    let kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    kept.since(since)
}

#[cfg(test)]
mod tests {
    use multishell_test_support::rerun::{is_rerun, rerun_arguments, rerun_environment};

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
        let mut kept = KeptLines::none();
        for number in 0..=LINES_KEPT {
            kept.add(SystemTime::UNIX_EPOCH, number.to_string());
        }
        assert_eq!(kept.lines.len(), LINES_KEPT);
        assert_eq!(kept.lines[0].text, "1");
        assert_eq!(kept.lines[0].sequence, 1);
    }

    #[test]
    fn a_busy_programs_reports_push_out_no_other_line_and_are_listed_among_them_as_they_came() {
        let at = SystemTime::UNIX_EPOCH;
        let mut kept = KeptLines::none();
        kept.add(at, "before".to_owned());
        for _ in 0..=LINES_KEPT {
            kept.add_program_report(at, "working".to_owned());
        }
        kept.add(at, "after".to_owned());

        let lines = kept.since(at);

        assert_eq!(lines.len(), LINES_KEPT + 2);
        assert_eq!(lines[0].text, "before");
        assert_eq!(lines[1].text, "working");
        assert_eq!(lines[LINES_KEPT + 1].text, "after");
        assert!(lines.is_sorted_by_key(|line| line.sequence));
    }

    #[test]
    fn a_line_logged_once_standard_error_has_hung_up_is_no_panic() {
        if is_rerun() {
            return log_line("nobody reads this".to_owned());
        }
        let (reader, writer) = io::pipe().unwrap();
        drop(reader);
        let name = "process_log::tests::a_line_logged_once_standard_error_has_hung_up_is_no_panic";
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(rerun_arguments(name))
            .envs(rerun_environment())
            .stderr(writer)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && said.contains("1 passed"),
            "{said}"
        );
    }
}
