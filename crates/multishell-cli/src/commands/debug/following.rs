//! What the app keeps adding to, printed a record a line as it lands, until as many as asked, the
//! app goes or no one reads on.

use std::io;
use std::time::{Duration, SystemTime};

use multishell_daemon::control::ControlRequest;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use serde_json::Value;

use crate::Environment;
use crate::control::{no_answer_failure, output};
use crate::outcome::{Failure, Outcome};
use crate::standard_output::{end_unread, print_text};

/// A sample lands once a second, so a look sooner finds nothing more.
const LOOK_INTERVAL: Duration = Duration::from_secs(1);

pub(super) struct Record {
    pub(super) sequence: u64,
    pub(super) value: Value,
}

/// What the app answered `request` with, oldest first.
pub(super) fn records(
    request: &ControlRequest,
    environment: &Environment,
) -> Result<Vec<Record>, Failure> {
    let told = output(request, environment)?.unwrap_or_else(|| "[]".to_owned());
    let values: Vec<Value> =
        serde_json::from_str(&told).map_err(|error| Failure::Said(error.to_string()))?;
    let numbered = |value: Value| {
        Some(Record {
            sequence: value["sequence"].as_u64()?,
            value,
        })
    };
    let records: Option<Vec<Record>> = values.into_iter().map(numbered).collect();
    records.ok_or_else(no_answer_failure)
}

pub(super) fn number_after(records: &[Record]) -> u64 {
    records.last().map_or(0, |newest| newest.sequence + 1)
}

pub(super) struct Following<'a> {
    /// The number the first record to print has at least.
    pub(super) next: u64,
    /// `None` goes on until something else ends it.
    pub(super) stop_after: Option<usize>,
    /// Asks for what landed in the time since the last look, or more.
    pub(super) look_back: &'a dyn Fn(Duration) -> ControlRequest,
    pub(super) line_of: &'a dyn Fn(&Value) -> String,
}

/// An app that quits ends it in the words any command says that in.
pub(super) fn follow(following: Following<'_>, environment: &Environment) -> Outcome {
    let Following {
        mut next,
        stop_after,
        look_back,
        line_of,
    } = following;
    let mut left = stop_after.unwrap_or(usize::MAX);
    let mut looked_at = SystemTime::now();
    while left > 0 {
        std::thread::sleep(LOOK_INTERVAL);
        if is_output_unread() {
            end_unread();
        }
        // By the wall clock, as the other stands still while the machine sleeps.
        let since_last_look = looked_at.elapsed().unwrap_or_default();
        looked_at = SystemTime::now();
        let looked = records(&look_back(since_last_look), environment)?;
        if is_from_an_app_started_again(&looked, next) {
            next = 0;
        }
        let fresh = looked.iter().filter(|record| record.sequence >= next);
        let fresh: Vec<_> = fresh.take(left).collect();
        print_lines(fresh.iter().map(|record| line_of(&record.value)))?;
        left -= fresh.len();
        next = next.max(number_after(&looked));
    }
    Ok(())
}

/// An app numbers its records from 0, and a look finds its newest whenever it finds any.
fn is_from_an_app_started_again(looked: &[Record], next: u64) -> bool {
    !looked.is_empty() && number_after(looked) < next
}

pub(super) fn print_lines(lines: impl Iterator<Item = String>) -> Outcome {
    print_text(&lines.map(|line| line + "\n").collect::<String>())
}

/// Whether the reader of our output has gone, so a follower with nothing to print
/// does not outlive it. macOS says so only where asked if it can write.
fn is_output_unread() -> bool {
    let stdout = io::stdout();
    let mut watched = [PollFd::new(&stdout, PollFlags::OUT)];
    let answered = poll(&mut watched, Some(&Timespec::default()));
    let gone = PollFlags::HUP | PollFlags::ERR;
    answered.is_ok() && watched[0].revents().intersects(gone)
}
