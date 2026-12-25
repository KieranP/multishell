//! A moment on a clock that goes on while the machine sleeps, for time a user is
//! shown or a read is paced by; see docs/develop/app-architecture.md.

use std::ops::Add;
use std::time::{Duration, Instant};

use rustix::time::{ClockId, clock_gettime};

/// Darwin's goes on "while the system is asleep", clock_gettime(3) says.
#[cfg(target_os = "macos")]
const CLOCK: ClockId = ClockId::Monotonic;
/// Linux's `Monotonic` stops, and clock_gettime(2) says this one does not.
#[cfg(not(target_os = "macos"))]
const CLOCK: ClockId = ClockId::Boottime;

const NANOSECONDS_PER_SECOND: i64 = 1_000_000_000;

/// Means nothing on another machine, so what crosses to one is a `Duration`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContinuousInstant {
    /// Below zero for what began on another host before this machine started.
    nanoseconds_since_start: i64,
}

impl ContinuousInstant {
    pub fn now() -> ContinuousInstant {
        let time = clock_gettime(CLOCK);
        ContinuousInstant {
            nanoseconds_since_start: time
                .tv_sec
                .saturating_mul(NANOSECONDS_PER_SECOND)
                .saturating_add(time.tv_nsec),
        }
    }

    pub fn elapsed(self) -> Duration {
        ContinuousInstant::now().saturating_duration_since(self)
    }

    /// Zero where `earlier` is the later of the two.
    pub fn saturating_duration_since(self, earlier: ContinuousInstant) -> Duration {
        let nanoseconds = self
            .nanoseconds_since_start
            .saturating_sub(earlier.nanoseconds_since_start);
        Duration::from_nanos(u64::try_from(nanoseconds).unwrap_or(0))
    }

    /// `None` for a span of centuries, which no clock reaches.
    pub fn checked_sub(self, span: Duration) -> Option<ContinuousInstant> {
        let span = i64::try_from(span.as_nanos()).ok()?;
        Some(ContinuousInstant {
            nanoseconds_since_start: self.nanoseconds_since_start.checked_sub(span)?,
        })
    }

    /// When a timer set at `now` is to fire for this moment. Timers stop while
    /// the machine sleeps, so one set before a sleep fires late by its length.
    pub fn timer_deadline(self, now: ContinuousInstant) -> Instant {
        Instant::now() + self.saturating_duration_since(now)
    }
}

impl Add<Duration> for ContinuousInstant {
    type Output = ContinuousInstant;

    fn add(self, span: Duration) -> ContinuousInstant {
        let span = i64::try_from(span.as_nanos()).unwrap_or(i64::MAX);
        ContinuousInstant {
            nanoseconds_since_start: self.nanoseconds_since_start.saturating_add(span),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    fn time_since_the_machine_started() -> Duration {
        let answer = std::process::Command::new("/usr/sbin/sysctl")
            .args(["-n", "kern.boottime"])
            .output()
            .unwrap();
        let answer = String::from_utf8(answer.stdout).unwrap();
        let seconds = answer.split(['=', ',']).nth(1).unwrap().trim();
        let started = std::time::UNIX_EPOCH + Duration::from_secs(seconds.parse().unwrap());
        started.elapsed().unwrap()
    }

    #[cfg(not(target_os = "macos"))]
    fn time_since_the_machine_started() -> Duration {
        let uptime = std::fs::read_to_string("/proc/uptime").unwrap();
        let seconds = uptime.split_whitespace().next().unwrap();
        Duration::from_secs_f64(seconds.parse().unwrap())
    }

    #[test]
    fn the_clock_has_counted_all_the_time_since_the_machine_started() {
        let counted = ContinuousInstant::now().nanoseconds_since_start;
        let counted = Duration::from_nanos(u64::try_from(counted).unwrap());
        let since_start = time_since_the_machine_started();

        assert!(
            counted.abs_diff(since_start) < Duration::from_secs(60),
            "{counted:?} counted of {since_start:?}"
        );
    }

    #[test]
    fn a_span_before_the_machine_started_is_still_counted_back_from_now() {
        let now = ContinuousInstant::now();
        let ten_years = Duration::from_secs(10 * 365 * 86_400);
        let began = now.checked_sub(ten_years).unwrap();

        assert_eq!(now.saturating_duration_since(began), ten_years);
        assert_eq!(began.saturating_duration_since(now), Duration::ZERO);
        assert_eq!(began + ten_years, now);
        assert_eq!(now.checked_sub(Duration::MAX), None);
    }

    #[test]
    fn a_timer_for_a_moment_passed_in_the_machines_sleep_fires_at_once() {
        let set_at = ContinuousInstant::now();
        let due = set_at + Duration::from_secs(600);
        let awake_again = set_at + Duration::from_secs(8 * 3600);

        assert!(due.timer_deadline(set_at) > Instant::now() + Duration::from_secs(590));
        assert!(due.timer_deadline(awake_again) <= Instant::now());
    }
}
