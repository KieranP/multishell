//! Whether a wait by the clock is over.

use std::time::{Duration, SystemTime};

/// A clock set back reads as passed, or a wait could last until it caught up.
pub(super) fn has_passed(wait: Duration, since: SystemTime, now: SystemTime) -> bool {
    now.duration_since(since).map_or(true, |gone| gone >= wait)
}
