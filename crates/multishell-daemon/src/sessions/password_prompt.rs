//! Whether a session's program is at a password prompt. Nothing tells the daemon when a program
//! turns echo off, so it looks. See docs/design/terminals/engine-and-config.md.

use std::os::fd::AsFd;
use std::time::{Duration, Instant};

use rustix::termios::{LocalModes, tcgetattr};

/// Ghostty's `TERMIOS_POLL_MS`.
const CHECK_INTERVAL: Duration = Duration::from_millis(200);
const QUIET_CHECK_INTERVAL: Duration = Duration::from_secs(1);
const BUSY_AFTER_ACTIVITY: Duration = Duration::from_secs(2);

#[derive(Debug, Default)]
pub(super) struct PasswordPrompt {
    is_up: bool,
    is_seen: bool,
    next_check: Option<Instant>,
    last_activity: Option<Instant>,
}

impl PasswordPrompt {
    pub(super) fn is_up(&self) -> bool {
        self.is_up
    }

    /// Looked for only while the session is seen, at once as it comes to be,
    /// and a prompt that is up is watched until it goes.
    pub(super) fn follow_seen(&mut self, is_seen: bool, now: Instant) {
        self.is_seen = is_seen;
        self.last_activity = Some(now);
        self.next_check = (is_seen || self.is_up).then_some(now);
    }

    /// Something printed or typed, which a prompt comes and goes with.
    pub(super) fn note_activity(&mut self, now: Instant) {
        self.last_activity = Some(now);
        self.next_check = self.next_check.map(|due| due.min(now + CHECK_INTERVAL));
    }

    pub(super) fn next_check(&self) -> Option<Instant> {
        self.next_check
    }

    /// Whether the prompt came or went since the last check.
    pub(super) fn check(&mut self, pty: impl AsFd, now: Instant) -> bool {
        let is_up = reads_unechoed_line(pty);
        let is_busy = self
            .last_activity
            .is_some_and(|last| now < last + BUSY_AFTER_ACTIVITY);
        let interval = if is_busy {
            CHECK_INTERVAL
        } else {
            QUIET_CHECK_INTERVAL
        };
        self.next_check = (self.is_seen || is_up).then_some(now + interval);
        std::mem::replace(&mut self.is_up, is_up) != is_up
    }

    pub(super) fn end(&mut self) {
        *self = PasswordPrompt::default();
    }
}

/// Ghostty's own test. A program that edits its line itself, as a shell does,
/// turns echo off too, but not line by line reading with it.
fn reads_unechoed_line(pty: impl AsFd) -> bool {
    tcgetattr(pty).is_ok_and(|settings| {
        settings.local_modes.contains(LocalModes::ICANON)
            && !settings.local_modes.contains(LocalModes::ECHO)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use multishell_core::shared::terminal::TerminalSize;

    #[tokio::test]
    async fn a_prompt_is_an_unechoed_line_and_not_a_program_that_reads_key_by_key() {
        let size = TerminalSize {
            columns: 80,
            rows: 24,
            cell_width: 8,
            cell_height: 16,
        };
        let (controller, _replica) = crate::pty::open(size).unwrap();
        let set = |modes: &[(LocalModes, bool)]| {
            let mut settings = tcgetattr(&controller).unwrap();
            for (mode, is_on) in modes {
                settings.local_modes.set(*mode, *is_on);
            }
            let now = rustix::termios::OptionalActions::Now;
            rustix::termios::tcsetattr(&controller, now, &settings).unwrap();
        };
        let now = Instant::now();
        let mut prompt = PasswordPrompt::default();
        prompt.follow_seen(true, now);
        assert_eq!(prompt.next_check(), Some(now));

        assert!(!prompt.check(&controller, now));
        assert_eq!(prompt.next_check(), Some(now + CHECK_INTERVAL));
        set(&[(LocalModes::ECHO, false)]);
        assert!(prompt.check(&controller, now) && prompt.is_up());
        assert!(!prompt.check(&controller, now));
        prompt.follow_seen(false, now);
        assert_eq!(prompt.next_check(), Some(now));
        set(&[(LocalModes::ICANON, false)]);
        assert!(prompt.check(&controller, now) && !prompt.is_up());
        assert_eq!(prompt.next_check(), None);
    }

    #[tokio::test]
    async fn a_quiet_session_is_looked_at_seldom_until_something_is_printed_or_typed() {
        let size = TerminalSize {
            columns: 80,
            rows: 24,
            cell_width: 8,
            cell_height: 16,
        };
        let (controller, _replica) = crate::pty::open(size).unwrap();
        let start = Instant::now();
        let mut prompt = PasswordPrompt::default();
        prompt.follow_seen(true, start);
        prompt.check(&controller, start);
        assert_eq!(prompt.next_check(), Some(start + CHECK_INTERVAL));

        let quiet = start + BUSY_AFTER_ACTIVITY;
        prompt.check(&controller, quiet);
        assert_eq!(prompt.next_check(), Some(quiet + QUIET_CHECK_INTERVAL));

        let typed = quiet + Duration::from_millis(10);
        prompt.note_activity(typed);
        assert_eq!(prompt.next_check(), Some(typed + CHECK_INTERVAL));
        prompt.note_activity(typed + CHECK_INTERVAL / 2);
        assert_eq!(prompt.next_check(), Some(typed + CHECK_INTERVAL));

        prompt.follow_seen(false, typed);
        prompt.check(&controller, typed);
        prompt.note_activity(typed);
        assert_eq!(prompt.next_check(), None);
    }
}
