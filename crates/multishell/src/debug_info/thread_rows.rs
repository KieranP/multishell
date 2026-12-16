//! CPU Breakdown: the app's threads over the range, under the groups the CPU
//! tile splits them into.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use super::figure_text;
use super::metric::DebugSeries;
use super::range::DebugRange;
use super::table_rows::{
    Cell, ColumnWidth, DebugTable, Disclosure, Heading, OpenableRow, RowLevel, RowName, TableRow,
};
use super::table_sort::{SortColumn, SortKey, SortedRow, TableSort};
use crate::debug_tools::{DebugSample, ThreadGroup};
use crate::words::t;

const COLUMNS_WIDTH_IN_EMS: f32 = 36.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ThreadColumn {
    Thread,
    ThreadCount,
    MeanPercent,
    CpuTime,
}

/// A group's threads or those sharing a name, added up.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ThreadRow {
    title: String,
    /// The most any one sample saw.
    thread_count: usize,
    cpu_time: Duration,
    /// Over the range's seconds: 100 is one core busy throughout.
    mean_percent: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ThreadGroupRow {
    group: ThreadGroup,
    all: ThreadRow,
    threads: Vec<ThreadRow>,
}

impl SortColumn for ThreadColumn {
    fn sorts_ascending_first(self) -> bool {
        self == ThreadColumn::Thread
    }

    fn sort_title(self) -> String {
        match self {
            ThreadColumn::Thread => t!("debug-sort-thread"),
            ThreadColumn::ThreadCount => t!("debug-sort-thread-count"),
            ThreadColumn::MeanPercent => t!("debug-sort-mean-percent"),
            ThreadColumn::CpuTime => t!("debug-sort-cpu-time"),
        }
    }
}

impl SortedRow<ThreadColumn> for ThreadRow {
    fn sort_name(&self) -> String {
        self.title.clone()
    }

    fn sort_key(&self, column: ThreadColumn) -> Option<SortKey> {
        Some(match column {
            ThreadColumn::Thread => SortKey::Text(self.title.clone()),
            ThreadColumn::ThreadCount => SortKey::Number(self.thread_count as f64),
            ThreadColumn::MeanPercent => SortKey::Number(self.mean_percent),
            ThreadColumn::CpuTime => SortKey::Number(self.cpu_time.as_secs_f64()),
        })
    }
}

impl SortedRow<ThreadColumn> for ThreadGroupRow {
    fn sort_name(&self) -> String {
        self.all.sort_name()
    }

    fn sort_key(&self, column: ThreadColumn) -> Option<SortKey> {
        self.all.sort_key(column)
    }
}

/// Of the samples whose threads were read, over those samples' seconds alone.
pub(super) fn thread_groups(
    samples: &[&DebugSample],
    sort: TableSort<ThreadColumn>,
) -> Vec<ThreadGroupRow> {
    let mut seconds = 0.0;
    let mut tallies: HashMap<(ThreadGroup, &str), (usize, Duration)> = HashMap::new();
    let mut most_threads: HashMap<ThreadGroup, usize> = HashMap::new();
    for threads in samples.iter().filter_map(|it| it.thread_cpu.as_ref()) {
        seconds += threads.elapsed().as_secs_f64();
        let mut counts: HashMap<ThreadGroup, usize> = HashMap::new();
        for (key, tally) in threads.tallies() {
            let (thread_count, cpu_time) = tallies.entry((key.group, &key.name)).or_default();
            *thread_count = tally.thread_count.max(*thread_count);
            *cpu_time += tally.cpu_time;
            *counts.entry(key.group).or_default() += tally.thread_count;
        }
        for (group, count) in counts {
            let most = most_threads.entry(group).or_default();
            *most = count.max(*most);
        }
    }
    let row = |title, thread_count, cpu_time: Duration| ThreadRow {
        title,
        thread_count,
        cpu_time,
        mean_percent: if seconds > 0.0 {
            cpu_time.as_secs_f64() / seconds * 100.0
        } else {
            0.0
        },
    };
    let mut groups: Vec<ThreadGroupRow> = most_threads
        .into_iter()
        .map(|(group, thread_count)| {
            let threads: Vec<ThreadRow> = tallies
                .iter()
                .filter(|((of, _), _)| *of == group)
                .map(|((_, name), (count, spent))| row(thread_title(group, name), *count, *spent))
                .collect();
            let cpu_time = threads.iter().map(|thread| thread.cpu_time).sum();
            ThreadGroupRow {
                group,
                all: row(group_title(group), thread_count, cpu_time),
                threads,
            }
        })
        .collect();
    sort_thread_groups(&mut groups, sort);
    groups
}

pub(super) fn sort_thread_groups(groups: &mut [ThreadGroupRow], sort: TableSort<ThreadColumn>) {
    for group in groups.iter_mut() {
        sort.sort(&mut group.threads);
    }
    sort.sort(groups);
}

fn group_title(group: ThreadGroup) -> String {
    match group {
        ThreadGroup::Main => t!("debug-main-thread"),
        ThreadGroup::Terminals => t!("debug-terminal-threads"),
        ThreadGroup::Other => t!("debug-other-threads"),
    }
}

fn thread_title(group: ThreadGroup, name: &str) -> String {
    match group {
        ThreadGroup::Main => group_title(group),
        _ if name.is_empty() => t!("debug-unnamed-thread"),
        _ => name.to_owned(),
    }
}

fn band(group: ThreadGroup) -> DebugSeries {
    match group {
        ThreadGroup::Main => DebugSeries::MainThread,
        ThreadGroup::Terminals => DebugSeries::TerminalThreads,
        ThreadGroup::Other => DebugSeries::OtherThreads,
    }
}

impl ThreadRow {
    fn drawn(&self, name: RowName, level: RowLevel, disclosure: Disclosure) -> TableRow {
        let mean = figure_text::percent(self.mean_percent);
        let cpu_time = figure_text::duration(self.cpu_time);
        let spoken = [
            Some(self.title.clone()),
            Some(t!("debug-thread-count", count = self.thread_count)),
            Some(t!("spoken-mean-cpu", percent = mean.clone())),
            Some(t!("spoken-cpu-time", duration = cpu_time.clone())),
            disclosure.spoken(),
        ];
        TableRow {
            name,
            spoken: spoken.into_iter().flatten().collect::<Vec<_>>().join(", "),
            level,
            disclosure,
            cells: vec![
                Cell::Figure(self.thread_count.to_string(), ColumnWidth::Count),
                Cell::Figure(mean.clone(), ColumnWidth::Duration),
                Cell::Figure(cpu_time.clone(), ColumnWidth::Duration),
            ],
            headline: vec![Cell::Figure(cpu_time, ColumnWidth::Fits)],
            captions: vec![t!(
                "debug-thread-summary",
                threads = t!("debug-thread-count", count = self.thread_count),
                mean = mean
            )],
        }
    }
}

pub(super) fn cpu_breakdown(
    groups: &[ThreadGroupRow],
    sort: TableSort<ThreadColumn>,
    range: DebugRange,
    expanded: &HashSet<OpenableRow>,
) -> DebugTable<ThreadColumn> {
    let mut rows = Vec::new();
    for group in groups {
        let key = OpenableRow::Threads(group.group);
        // The main thread is one thread, which its row already is.
        let is_openable = group.group != ThreadGroup::Main;
        let is_expanded = is_openable && expanded.contains(&key);
        let disclosure = if is_openable {
            Disclosure::of(key, is_expanded)
        } else {
            Disclosure::NotExpandable
        };
        let name = RowName::InBand(group.all.title.clone(), band(group.group));
        rows.push(group.all.drawn(name, RowLevel::Top, disclosure));
        if is_expanded {
            rows.extend(group.threads.iter().map(|thread| {
                let name = RowName::Nested {
                    name: thread.title.clone(),
                    indent_level: 0,
                    is_monospaced: true,
                };
                thread.drawn(name, RowLevel::Nested, Disclosure::NotExpandable)
            }));
        }
    }
    let heading = Heading::new;
    DebugTable {
        id: "cpu-breakdown",
        title: t!("debug-cpu-breakdown"),
        caption: t!(
            "debug-range-caption",
            range = range.title(),
            sort = sort.column.sort_title()
        ),
        sort,
        headings: vec![
            heading(
                ThreadColumn::Thread,
                t!("debug-column-thread"),
                ColumnWidth::Fills,
            ),
            heading(
                ThreadColumn::ThreadCount,
                t!("debug-column-threads"),
                ColumnWidth::Count,
            ),
            heading(
                ThreadColumn::MeanPercent,
                t!("debug-column-mean"),
                ColumnWidth::Duration,
            ),
            heading(
                ThreadColumn::CpuTime,
                t!("debug-column-total"),
                ColumnWidth::Duration,
            ),
        ],
        columns_width_in_ems: COLUMNS_WIDTH_IN_EMS,
        has_chevrons: true,
        rows,
        empty_text: Some(t!("debug-no-threads")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::debug_tools::tests::{sample, thread_cpu_by_name};

    fn reading(spent: &[(&str, u64)]) -> DebugSample {
        DebugSample {
            thread_cpu: Some(thread_cpu_by_name(spent)),
            ..sample(0)
        }
    }

    fn by_cpu_time() -> TableSort<ThreadColumn> {
        TableSort::by(ThreadColumn::CpuTime)
    }

    fn drawn(samples: &[DebugSample], expanded: &[ThreadGroup]) -> DebugTable<ThreadColumn> {
        let groups = thread_groups(&samples.iter().collect::<Vec<_>>(), by_cpu_time());
        let expanded = expanded.iter().copied().map(OpenableRow::Threads).collect();
        cpu_breakdown(&groups, by_cpu_time(), DebugRange::FiveMinutes, &expanded)
    }

    #[test]
    fn threads_add_up_by_name_under_their_groups_over_the_ranges_seconds() {
        let samples = [
            reading(&[("main", 500), ("worker", 100), ("worker", 100), ("", 40)]),
            reading(&[("main", 100), ("worker", 200), ("", 0)]),
            sample(2),
        ];
        let table = drawn(&samples, &[ThreadGroup::Other]);

        let rows: Vec<_> = table
            .rows
            .iter()
            .map(|row| (row.name_for_test(), row.cell_texts_for_test()))
            .collect();
        assert_eq!(
            rows,
            [
                ("Main thread", vec!["1", "30%", "600 ms"]),
                ("Other threads", vec!["3", "22%", "440 ms"]),
                ("worker", vec!["2", "20%", "400 ms"]),
                ("Unnamed", vec!["1", "2%", "40 ms"]),
            ]
        );
        assert_eq!(table.caption, "Last 5 min, by total CPU time");
        assert_eq!(table.rows[0].captions, ["1 thread · mean 30%"]);
        let spoken: Vec<_> = table.rows.iter().map(|row| &row.spoken).collect();
        assert_eq!(
            spoken,
            [
                "Main thread, 1 thread, mean 30% CPU, 600 ms CPU time",
                "Other threads, 3 threads, mean 22% CPU, 440 ms CPU time, expanded",
                "worker, 2 threads, mean 20% CPU, 400 ms CPU time",
                "Unnamed, 1 thread, mean 2% CPU, 40 ms CPU time",
            ]
        );
    }

    #[test]
    fn every_group_but_the_main_thread_opens_and_stays_shut_until_it_is() {
        let samples = [reading(&[("main", 500), ("multishell-sessions", 100)])];
        let table = drawn(&samples, &[]);
        let terminals = OpenableRow::Threads(ThreadGroup::Terminals);
        let disclosures: Vec<_> = table.rows.iter().map(|row| row.disclosure).collect();
        assert_eq!(
            disclosures,
            [Disclosure::NotExpandable, Disclosure::Collapsed(terminals)]
        );
    }

    #[test]
    fn both_levels_go_in_the_order_the_header_picks() {
        let samples = [reading(&[("main", 1), ("b", 5), ("a", 2)])];
        let samples: Vec<_> = samples.iter().collect();
        let mut groups = thread_groups(&samples, by_cpu_time());
        let titles = |groups: &[ThreadGroupRow]| -> Vec<String> {
            let other = groups.iter().find(|it| it.threads.len() == 2).unwrap();
            let first = groups[0].all.title.clone();
            let threads = other.threads.iter().map(|it| it.title.clone());
            std::iter::once(first).chain(threads).collect()
        };
        assert_eq!(titles(&groups), ["Other threads", "b", "a"]);

        sort_thread_groups(&mut groups, TableSort::by(ThreadColumn::Thread));
        assert_eq!(titles(&groups), ["Main thread", "a", "b"]);
    }

    #[test]
    fn a_range_whose_threads_were_never_read_lists_none() {
        let table = drawn(&[sample(0)], &[]);
        assert!(table.rows.is_empty());
        assert_eq!(
            table.empty_text.as_deref(),
            Some("No thread readings in this range")
        );
    }
}
