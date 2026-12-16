//! CLI Activity: every command git, `gh` and `circleci` ran over the range, on
//! every host.

use std::collections::HashMap;

use super::figure_text::{self, no_value};
use super::range::DebugRange;
use super::table_rows::{
    Cell, ColumnWidth, DebugTable, Disclosure, Heading, RowLevel, RowName, TableRow,
};
use super::table_sort::{SortColumn, SortKey, SortedRow, TableSort};
use crate::debug_tools::{DebugSample, RunPlace, RunTally};
use crate::words::t;

const COLUMNS_WIDTH_IN_EMS: f32 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CliActivityColumn {
    Command,
    Runs,
    TotalDuration,
    MeanDuration,
    SlowestDuration,
    MeanPeakMemory,
    PeakMemory,
    SlowestLocation,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct CliActivityRow {
    command: String,
    tally: RunTally,
    /// Where the slowest ran.
    slowest_location: Option<String>,
}

impl CliActivityRow {
    fn drawn(&self) -> TableRow {
        let total = figure_text::duration(self.tally.total_duration);
        let mean = figure_text::duration(self.tally.mean_duration());
        let slowest = figure_text::duration(self.tally.slowest_duration);
        let mean_memory = self.tally.mean_peak_memory().map(figure_text::memory);
        let peak_memory = self.tally.peak_memory.map(figure_text::memory);
        let timing = t!(
            "debug-timing-summary",
            count = t!("debug-run-count", count = self.tally.run_count),
            mean = mean.clone(),
            slowest = slowest.clone()
        );
        let timing = match &self.slowest_location {
            Some(location) => t!(
                "debug-timing-summary-in",
                timing = timing,
                location = location.clone()
            ),
            None => timing,
        };
        let memory = mean_memory
            .clone()
            .zip(peak_memory.clone())
            .map(|(mean, peak)| t!("debug-run-memory-summary", mean = mean, peak = peak));
        let duration = |text| Cell::Figure(text, ColumnWidth::Duration);
        let memory_figure =
            |text: Option<String>| Cell::Figure(text.unwrap_or_else(no_value), ColumnWidth::Memory);
        let captions: Vec<_> = std::iter::once(timing).chain(memory).collect();
        let mut spoken = vec![
            self.command.clone(),
            t!("spoken-total", figure = total.clone()),
        ];
        spoken.extend(captions.iter().cloned());
        TableRow {
            name: RowName::Command(self.command.clone()),
            spoken: spoken.join(", "),
            level: RowLevel::Top,
            disclosure: Disclosure::NotExpandable,
            cells: vec![
                Cell::Figure(self.tally.run_count.to_string(), ColumnWidth::Count),
                duration(total.clone()),
                duration(mean),
                duration(slowest),
                memory_figure(mean_memory),
                memory_figure(peak_memory),
                Cell::Words(self.slowest_location.clone().unwrap_or_default()),
            ],
            headline: vec![Cell::Figure(total, ColumnWidth::Fits)],
            captions,
        }
    }
}

impl SortColumn for CliActivityColumn {
    fn sorts_ascending_first(self) -> bool {
        matches!(
            self,
            CliActivityColumn::Command | CliActivityColumn::SlowestLocation
        )
    }

    fn sort_title(self) -> String {
        match self {
            CliActivityColumn::Command => t!("debug-sort-command"),
            CliActivityColumn::Runs => t!("debug-sort-runs"),
            CliActivityColumn::TotalDuration => t!("debug-sort-total-duration"),
            CliActivityColumn::MeanDuration => t!("debug-sort-mean-duration"),
            CliActivityColumn::SlowestDuration => t!("debug-sort-slowest-duration"),
            CliActivityColumn::MeanPeakMemory => t!("debug-sort-mean-peak-memory"),
            CliActivityColumn::PeakMemory => t!("debug-sort-peak-memory"),
            CliActivityColumn::SlowestLocation => t!("debug-sort-slowest-location"),
        }
    }
}

impl SortedRow<CliActivityColumn> for CliActivityRow {
    fn sort_name(&self) -> String {
        self.command.clone()
    }

    fn sort_key(&self, column: CliActivityColumn) -> Option<SortKey> {
        let figure = match column {
            CliActivityColumn::Command => return Some(SortKey::Text(self.command.clone())),
            CliActivityColumn::SlowestLocation => {
                return self.slowest_location.clone().map(SortKey::Text);
            }
            CliActivityColumn::Runs => f64::from(self.tally.run_count),
            CliActivityColumn::TotalDuration => self.tally.total_duration.as_secs_f64(),
            CliActivityColumn::MeanDuration => self.tally.mean_duration().as_secs_f64(),
            CliActivityColumn::SlowestDuration => self.tally.slowest_duration.as_secs_f64(),
            CliActivityColumn::MeanPeakMemory => self.tally.mean_peak_memory()? as f64,
            CliActivityColumn::PeakMemory => self.tally.peak_memory? as f64,
        };
        Some(SortKey::Number(figure))
    }
}

pub(super) fn cli_activity_rows(
    samples: &[&DebugSample],
    location_of: &dyn Fn(&RunPlace) -> String,
    sort: TableSort<CliActivityColumn>,
) -> Vec<CliActivityRow> {
    let mut tallies: HashMap<&str, RunTally> = HashMap::new();
    for (command, tally) in samples.iter().flat_map(|sample| &sample.runs) {
        tallies.entry(command).or_default().merge(tally);
    }
    let mut rows: Vec<CliActivityRow> = tallies
        .into_iter()
        .map(|(command, tally)| CliActivityRow {
            command: command.to_owned(),
            slowest_location: tally.slowest_place.as_ref().map(location_of),
            tally,
        })
        .collect();
    sort.sort(&mut rows);
    rows
}

pub(super) fn cli_activity_table(
    rows: &[CliActivityRow],
    sort: TableSort<CliActivityColumn>,
    range: DebugRange,
) -> DebugTable<CliActivityColumn> {
    let heading = Heading::new;
    DebugTable {
        id: "cli-activity",
        title: t!("debug-cli-activity"),
        caption: t!(
            "debug-range-caption",
            range = range.title(),
            sort = sort.column.sort_title()
        ),
        sort,
        headings: vec![
            heading(
                CliActivityColumn::Command,
                t!("debug-column-command"),
                ColumnWidth::Fills,
            ),
            heading(
                CliActivityColumn::Runs,
                t!("debug-column-runs"),
                ColumnWidth::Count,
            ),
            heading(
                CliActivityColumn::TotalDuration,
                t!("debug-column-total"),
                ColumnWidth::Duration,
            ),
            heading(
                CliActivityColumn::MeanDuration,
                t!("debug-column-mean"),
                ColumnWidth::Duration,
            ),
            heading(
                CliActivityColumn::SlowestDuration,
                t!("debug-column-slowest"),
                ColumnWidth::Duration,
            ),
            heading(
                CliActivityColumn::MeanPeakMemory,
                t!("debug-column-mean-memory"),
                ColumnWidth::Memory,
            ),
            heading(
                CliActivityColumn::PeakMemory,
                t!("debug-column-peak-memory"),
                ColumnWidth::Memory,
            ),
            heading(
                CliActivityColumn::SlowestLocation,
                t!("debug-column-slowest-in"),
                ColumnWidth::Fills,
            ),
        ],
        columns_width_in_ems: COLUMNS_WIDTH_IN_EMS,
        has_chevrons: false,
        rows: rows.iter().map(CliActivityRow::drawn).collect(),
        empty_text: Some(t!("debug-no-cli-activity")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::debug_tools::tests::{sample, tally_of};

    fn running(runs: &[(&str, RunTally)]) -> DebugSample {
        DebugSample {
            runs: runs
                .iter()
                .map(|(command, tally)| ((*command).to_owned(), tally.clone()))
                .collect(),
            ..sample(0)
        }
    }

    fn by_total() -> TableSort<CliActivityColumn> {
        TableSort::by(CliActivityColumn::TotalDuration)
    }

    fn rows(samples: &[DebugSample], sort: TableSort<CliActivityColumn>) -> Vec<CliActivityRow> {
        let location_of = |place: &RunPlace| format!("demo / {}", place.directory);
        cli_activity_rows(&samples.iter().collect::<Vec<_>>(), &location_of, sort)
    }

    #[test]
    fn a_commands_runs_add_up_over_the_range_and_it_says_where_the_slowest_ran() {
        let samples = [
            running(&[
                ("git status", tally_of(40, "main", Some(1 << 20))),
                ("gh pr list", tally_of(900, "main", None)),
            ]),
            running(&[("git status", tally_of(60, "fix", Some(3 << 20)))]),
        ];
        let table = cli_activity_table(
            &rows(&samples, by_total()),
            by_total(),
            DebugRange::FifteenMinutes,
        );

        assert_eq!(table.rows[0].name_for_test(), "gh pr list");
        assert_eq!(
            table.rows[0].cell_texts_for_test(),
            [
                "1",
                "900 ms",
                "900 ms",
                "900 ms",
                "\u{2013}",
                "\u{2013}",
                "demo / main"
            ]
        );
        assert_eq!(
            table.rows[0].captions,
            ["1 run · mean 900 ms · slowest 900 ms in demo / main"]
        );
        assert_eq!(
            table.rows[1].cell_texts_for_test(),
            [
                "2",
                "100 ms",
                "50 ms",
                "60 ms",
                "2.00 MB",
                "3.00 MB",
                "demo / fix"
            ]
        );
        assert_eq!(
            table.rows[1].captions,
            [
                "2 runs · mean 50 ms · slowest 60 ms in demo / fix",
                "Memory 2.00 MB mean, 3.00 MB peak"
            ]
        );
        assert_eq!(table.caption, "Last 15 min, by total time");
        assert_eq!(
            table.rows[0].spoken,
            "gh pr list, 900 ms total, 1 run · mean 900 ms · slowest 900 ms in demo / main"
        );
    }

    #[test]
    fn each_column_sorts_by_its_own_figure_and_a_run_whose_memory_went_unread_goes_last() {
        let samples = [running(&[
            ("a", tally_of(10, "z", Some(1))),
            ("b", tally_of(20, "x", Some(9))),
            ("c", tally_of(30, "y", None)),
        ])];
        let order = |column| -> String {
            rows(&samples, TableSort::by(column))
                .iter()
                .map(|row| row.command.as_str())
                .collect()
        };
        assert_eq!(order(CliActivityColumn::Command), "abc");
        assert_eq!(order(CliActivityColumn::Runs), "abc");
        for longest_first in [
            CliActivityColumn::TotalDuration,
            CliActivityColumn::MeanDuration,
            CliActivityColumn::SlowestDuration,
        ] {
            assert_eq!(order(longest_first), "cba");
        }
        assert_eq!(order(CliActivityColumn::MeanPeakMemory), "bac");
        assert_eq!(order(CliActivityColumn::PeakMemory), "bac");
        assert_eq!(order(CliActivityColumn::SlowestLocation), "bca");
    }
}
