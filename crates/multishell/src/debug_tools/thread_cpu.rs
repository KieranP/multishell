//! The app's CPU over one sample, split by which thread spent it.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use multishell_daemon::{SESSION_OUTPUT_THREAD_NAME, SESSIONS_THREAD_NAME};
use multishell_platform::resource_usage::ThreadUsage;

use super::cpu_meter::percent_of_core;

/// Linux keeps this much of a thread's name.
const SHORTEST_CUT_NAME: usize = 15;

/// Which part of the app a thread works for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ThreadGroup {
    Main,
    /// One for each local pty reads it, and one parses what comes: the daemon's copy of each
    /// terminal. The window's own copies are parsed and drawn on the main one.
    Terminals,
    Other,
}

impl ThreadGroup {
    fn of(name: &str, is_main: bool) -> ThreadGroup {
        let is_cut = name.len() >= SHORTEST_CUT_NAME;
        let is_terminals = [SESSIONS_THREAD_NAME, SESSION_OUTPUT_THREAD_NAME]
            .into_iter()
            .any(|whole| name == whole || (is_cut && whole.starts_with(name)));
        if is_main {
            ThreadGroup::Main
        } else if is_terminals {
            ThreadGroup::Terminals
        } else {
            ThreadGroup::Other
        }
    }
}

/// The threads sharing a name and a group, so an unnamed worker stays apart
/// from the main thread.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ThreadKey {
    pub(crate) group: ThreadGroup,
    /// Empty where the threads were never named.
    pub(crate) name: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ThreadTally {
    pub(crate) thread_count: usize,
    pub(crate) cpu_time: Duration,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ThreadCpu {
    by_thread: HashMap<ThreadKey, ThreadTally>,
    elapsed: Duration,
}

impl ThreadCpu {
    pub(crate) fn percent_of(&self, group: ThreadGroup) -> Option<f64> {
        let spent = self
            .by_thread
            .iter()
            .filter(|(key, _)| key.group == group)
            .map(|(_, tally)| tally.cpu_time)
            .sum();
        percent_of_core(spent, self.elapsed)
    }

    pub(crate) fn tallies(&self) -> impl Iterator<Item = (&ThreadKey, &ThreadTally)> {
        self.by_thread.iter()
    }

    /// The seconds its CPU was spent over.
    pub(crate) fn elapsed(&self) -> Duration {
        self.elapsed
    }

    pub(crate) fn thread_count(&self) -> usize {
        self.by_thread
            .values()
            .map(|tally| tally.thread_count)
            .sum()
    }
}

#[derive(Default)]
pub(super) struct ThreadCpuMeter {
    last_cpu_times: HashMap<u64, Duration>,
    last_reading_at: Option<Instant>,
}

impl ThreadCpuMeter {
    /// `None` for the first reading and where the threads could not be read. A thread not seen
    /// before started since, so all its time counts.
    pub(super) fn take_reading(
        &mut self,
        threads: &[ThreadUsage],
        at: Instant,
    ) -> Option<ThreadCpu> {
        if threads.is_empty() {
            return None;
        }
        let last_reading_at = self.last_reading_at.replace(at);
        let cpu_times = threads
            .iter()
            .map(|thread| (thread.id, thread.cpu_time))
            .collect();
        let last_cpu_times = std::mem::replace(&mut self.last_cpu_times, cpu_times);
        let mut by_thread: HashMap<ThreadKey, ThreadTally> = HashMap::new();
        for thread in threads {
            let key = ThreadKey {
                group: ThreadGroup::of(&thread.name, thread.is_main),
                name: thread.name.clone(),
            };
            let before = last_cpu_times.get(&thread.id).copied().unwrap_or_default();
            let tally = by_thread.entry(key).or_default();
            tally.thread_count += 1;
            // Less than before is another thread given the id of one that ended.
            tally.cpu_time += thread
                .cpu_time
                .checked_sub(before)
                .unwrap_or(thread.cpu_time);
        }
        Some(ThreadCpu {
            by_thread,
            elapsed: at.saturating_duration_since(last_reading_at?),
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// One thread each, having spent that share of a second.
    pub(crate) fn thread_cpu_of(main_percent: u64, terminals_percent: u64) -> ThreadCpu {
        thread_cpu_by_name(&[
            ("main", main_percent * 10),
            (SESSIONS_THREAD_NAME, terminals_percent * 10),
        ])
    }

    /// A thread each, with the milliseconds of one second it spent.
    pub(crate) fn thread_cpu_by_name(spent: &[(&str, u64)]) -> ThreadCpu {
        let mut meter = ThreadCpuMeter::default();
        let start = Instant::now();
        let threads: Vec<_> = (0..)
            .zip(spent)
            .map(|(id, (name, milliseconds))| thread(id, name, *milliseconds))
            .collect();
        meter.take_reading(&[thread(u64::MAX, "main", 0)], start);
        meter.take_reading(&threads, second_after(start)).unwrap()
    }

    fn thread(id: u64, name: &str, milliseconds: u64) -> ThreadUsage {
        ThreadUsage {
            id,
            name: name.to_owned(),
            is_main: name == "main",
            cpu_time: Duration::from_millis(milliseconds),
        }
    }

    fn second_after(start: Instant) -> Instant {
        start + Duration::from_secs(1)
    }

    #[test]
    fn the_main_thread_the_terminals_and_the_rest_each_take_their_share() {
        let mut meter = ThreadCpuMeter::default();
        let start = Instant::now();
        let threads = |added: u64| {
            [
                thread(1, "main", 100 + 2 * added),
                thread(2, SESSIONS_THREAD_NAME, 100 + added),
                thread(3, "", 100 + 3 * added),
            ]
        };
        assert_eq!(meter.take_reading(&threads(0), start), None);

        let cpu = meter
            .take_reading(&threads(100), second_after(start))
            .unwrap();

        assert_eq!(cpu.percent_of(ThreadGroup::Main), Some(20.0));
        assert_eq!(cpu.percent_of(ThreadGroup::Terminals), Some(10.0));
        assert_eq!(cpu.percent_of(ThreadGroup::Other), Some(30.0));
        assert_eq!(cpu.thread_count(), 3);
    }

    #[test]
    fn a_thread_reading_a_terminals_output_is_the_terminals() {
        assert_eq!(
            ThreadGroup::of(SESSION_OUTPUT_THREAD_NAME, false),
            ThreadGroup::Terminals
        );
    }

    #[test]
    fn a_name_linux_cut_short_is_still_the_terminals() {
        assert_eq!(
            ThreadGroup::of("multishell-sess", false),
            ThreadGroup::Terminals
        );
        assert_eq!(
            ThreadGroup::of("multishell-daem", false),
            ThreadGroup::Other
        );
        assert_eq!(ThreadGroup::of("multi", false), ThreadGroup::Other);
        assert_eq!(ThreadGroup::of("", false), ThreadGroup::Other);
    }

    #[test]
    fn a_thread_started_since_the_last_reading_counts_all_it_spent() {
        let mut meter = ThreadCpuMeter::default();
        let start = Instant::now();
        meter.take_reading(&[thread(1, "main", 0), thread(2, "a", 900)], start);

        let cpu = meter
            .take_reading(
                &[
                    thread(1, "main", 0),
                    thread(2, "a", 50),
                    thread(3, "a", 250),
                ],
                second_after(start),
            )
            .unwrap();

        assert_eq!(cpu.percent_of(ThreadGroup::Other), Some(30.0));
    }

    #[test]
    fn a_failed_read_leaves_the_next_measured_from_the_last_that_landed() {
        let mut meter = ThreadCpuMeter::default();
        let start = Instant::now();
        meter.take_reading(&[thread(1, "main", 0)], start);
        assert_eq!(meter.take_reading(&[], second_after(start)), None);

        let cpu = meter
            .take_reading(
                &[thread(1, "main", 1_000)],
                second_after(second_after(start)),
            )
            .unwrap();

        assert_eq!(cpu.percent_of(ThreadGroup::Main), Some(50.0));
    }
}
