//! The app's disk and wakeup counts since the last reading.

use multishell_platform::resource_usage::ProcessActivity;

/// Over one sample; `None` where the system keeps no such count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ActivityCounts {
    pub(crate) disk_bytes_read: Option<u64>,
    pub(crate) disk_bytes_written: Option<u64>,
    pub(crate) interrupt_wakeups: Option<u64>,
    pub(crate) package_idle_wakeups: Option<u64>,
}

#[derive(Default)]
pub(super) struct ActivityMeter {
    last: ProcessActivity,
}

impl ActivityMeter {
    /// A count not read keeps the last one that was, so the next takes in both.
    pub(super) fn take_reading(&mut self, activity: &ProcessActivity) -> ActivityCounts {
        let since = |last: &mut Option<u64>, now: Option<u64>| {
            let now = now?;
            last.replace(now).map(|before| now.saturating_sub(before))
        };
        ActivityCounts {
            disk_bytes_read: since(&mut self.last.disk_bytes_read, activity.disk_bytes_read),
            disk_bytes_written: since(
                &mut self.last.disk_bytes_written,
                activity.disk_bytes_written,
            ),
            interrupt_wakeups: since(&mut self.last.interrupt_wakeups, activity.interrupt_wakeups),
            package_idle_wakeups: since(
                &mut self.last.package_idle_wakeups,
                activity.package_idle_wakeups,
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(bytes: Option<u64>) -> ProcessActivity {
        ProcessActivity {
            disk_bytes_read: bytes,
            ..ProcessActivity::default()
        }
    }

    #[test]
    fn each_count_is_what_was_added_since_the_last_one_read() {
        let mut meter = ActivityMeter::default();
        let mut counted = |bytes| meter.take_reading(&read(bytes)).disk_bytes_read;

        assert_eq!(counted(Some(100)), None);
        assert_eq!(counted(Some(160)), Some(60));
        assert_eq!(counted(None), None);
        assert_eq!(counted(Some(170)), Some(10));
    }

    #[test]
    fn a_count_the_system_does_not_keep_is_missing_and_not_zero() {
        let mut meter = ActivityMeter::default();
        meter.take_reading(&read(Some(1)));
        assert_eq!(meter.take_reading(&read(Some(1))).interrupt_wakeups, None);
    }
}
