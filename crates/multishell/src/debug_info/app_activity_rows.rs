//! App Activity: the app's own work over the range, timed where it ran.

use multishell_daemon::WorkTally;

use super::figure_text::{self, no_value};
use super::range::DebugRange;
use super::table_rows::{
    Cell, ColumnWidth, DebugTable, Disclosure, Heading, RowLevel, RowName, TableRow,
};
use super::table_sort::{SortColumn, SortKey, SortedRow, TableSort};
use crate::debug_tools::DebugSample;
use crate::words::t;

const COLUMNS_WIDTH_IN_EMS: f32 = 46.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AppActivityColumn {
    Activity,
    Count,
    TotalDuration,
    MeanDuration,
    SlowestDuration,
    BytesWritten,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AppActivity {
    /// As its host's daemon settled each.
    StateReports,
    StateSaves,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct AppActivityRow {
    activity: AppActivity,
    tally: WorkTally,
}

impl AppActivityRow {
    fn title(&self) -> String {
        match self.activity {
            AppActivity::StateReports => t!("debug-state-reports-handled"),
            AppActivity::StateSaves => t!("debug-state-saves"),
        }
    }

    /// `None` for reports, which write nothing.
    fn bytes_written(&self) -> Option<u64> {
        (self.activity == AppActivity::StateSaves).then_some(self.tally.bytes_written)
    }

    fn drawn(&self) -> TableRow {
        let total = figure_text::duration(self.tally.total_duration);
        let mean = figure_text::duration(self.tally.mean_duration().unwrap_or_default());
        let slowest = figure_text::duration(self.tally.slowest_duration);
        let written = self.bytes_written().map(figure_text::memory);
        let timing = t!(
            "debug-timing-summary",
            count = t!("debug-time-count", count = self.tally.count),
            mean = mean.clone(),
            slowest = slowest.clone()
        );
        let captions: Vec<_> = std::iter::once(timing)
            .chain(
                written
                    .clone()
                    .map(|written| t!("debug-written", memory = written)),
            )
            .collect();
        let mut spoken = vec![self.title(), t!("spoken-total", figure = total.clone())];
        spoken.extend(captions.iter().cloned());
        TableRow {
            name: RowName::Plain(self.title()),
            spoken: spoken.join(", "),
            level: RowLevel::Top,
            disclosure: Disclosure::NotExpandable,
            cells: vec![
                Cell::Figure(self.tally.count.to_string(), ColumnWidth::Count),
                Cell::Figure(total.clone(), ColumnWidth::Duration),
                Cell::Figure(mean, ColumnWidth::Duration),
                Cell::Figure(slowest, ColumnWidth::Duration),
                Cell::Figure(written.unwrap_or_else(no_value), ColumnWidth::Memory),
            ],
            headline: vec![Cell::Figure(total, ColumnWidth::Fits)],
            captions,
        }
    }
}

impl SortColumn for AppActivityColumn {
    fn sorts_ascending_first(self) -> bool {
        self == AppActivityColumn::Activity
    }

    fn sort_title(self) -> String {
        match self {
            AppActivityColumn::Activity => t!("debug-sort-activity"),
            AppActivityColumn::Count => t!("debug-sort-count"),
            AppActivityColumn::TotalDuration => t!("debug-sort-total-duration"),
            AppActivityColumn::MeanDuration => t!("debug-sort-mean-duration"),
            AppActivityColumn::SlowestDuration => t!("debug-sort-slowest-duration"),
            AppActivityColumn::BytesWritten => t!("debug-sort-bytes-written"),
        }
    }
}

impl SortedRow<AppActivityColumn> for AppActivityRow {
    fn sort_name(&self) -> String {
        self.title()
    }

    fn sort_key(&self, column: AppActivityColumn) -> Option<SortKey> {
        let figure = match column {
            AppActivityColumn::Activity => return Some(SortKey::Text(self.title())),
            AppActivityColumn::Count => self.tally.count as f64,
            AppActivityColumn::TotalDuration => self.tally.total_duration.as_secs_f64(),
            AppActivityColumn::MeanDuration => self.tally.mean_duration()?.as_secs_f64(),
            AppActivityColumn::SlowestDuration => self.tally.slowest_duration.as_secs_f64(),
            AppActivityColumn::BytesWritten => self.bytes_written()? as f64,
        };
        Some(SortKey::Number(figure))
    }
}

/// A kind of work never done in the range is left out.
pub(super) fn app_activity_rows(
    samples: &[&DebugSample],
    sort: TableSort<AppActivityColumn>,
) -> Vec<AppActivityRow> {
    let mut reports = WorkTally::default();
    let mut saves = WorkTally::default();
    for sample in samples {
        reports.merge(&sample.state_reports);
        saves.merge(&sample.state_saves);
    }
    let mut rows = vec![
        AppActivityRow {
            activity: AppActivity::StateReports,
            tally: reports,
        },
        AppActivityRow {
            activity: AppActivity::StateSaves,
            tally: saves,
        },
    ];
    rows.retain(|row| row.tally.count > 0);
    sort.sort(&mut rows);
    rows
}

pub(super) fn app_activity_table(
    rows: &[AppActivityRow],
    sort: TableSort<AppActivityColumn>,
    range: DebugRange,
) -> DebugTable<AppActivityColumn> {
    let heading = Heading::new;
    DebugTable {
        id: "app-activity",
        title: t!("debug-app-activity"),
        caption: t!(
            "debug-range-caption",
            range = range.title(),
            sort = sort.column.sort_title()
        ),
        sort,
        headings: vec![
            heading(
                AppActivityColumn::Activity,
                t!("debug-column-activity"),
                ColumnWidth::Fills,
            ),
            heading(
                AppActivityColumn::Count,
                t!("debug-column-count"),
                ColumnWidth::Count,
            ),
            heading(
                AppActivityColumn::TotalDuration,
                t!("debug-column-total"),
                ColumnWidth::Duration,
            ),
            heading(
                AppActivityColumn::MeanDuration,
                t!("debug-column-mean"),
                ColumnWidth::Duration,
            ),
            heading(
                AppActivityColumn::SlowestDuration,
                t!("debug-column-slowest"),
                ColumnWidth::Duration,
            ),
            heading(
                AppActivityColumn::BytesWritten,
                t!("debug-column-written"),
                ColumnWidth::Memory,
            ),
        ],
        columns_width_in_ems: COLUMNS_WIDTH_IN_EMS,
        has_chevrons: false,
        rows: rows.iter().map(AppActivityRow::drawn).collect(),
        empty_text: Some(t!("debug-no-app-activity")),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::debug_tools::tests::sample;

    fn busy() -> DebugSample {
        let mut busy = sample(0);
        for milliseconds in [1, 3] {
            let spent = Duration::from_millis(milliseconds);
            busy.state_reports.add(spent, 0);
        }
        busy.state_saves.add(Duration::from_millis(9), 500);
        busy
    }

    fn titles(sort: TableSort<AppActivityColumn>) -> Vec<String> {
        app_activity_rows(&[&busy()], sort)
            .iter()
            .map(AppActivityRow::title)
            .collect()
    }

    #[test]
    fn each_kind_of_work_adds_up_over_the_range_with_a_dash_where_it_writes_nothing() {
        let sort = TableSort::by(AppActivityColumn::TotalDuration);
        let rows = app_activity_rows(&[&busy(), &busy()], sort);
        let table = app_activity_table(&rows, sort, DebugRange::OneMinute);

        let drawn: Vec<_> = table
            .rows
            .iter()
            .map(|row| (row.name_for_test(), row.cell_texts_for_test()))
            .collect();
        assert_eq!(
            drawn,
            [
                ("State saves", vec!["2", "18 ms", "9 ms", "9 ms", "0.98 KB"]),
                (
                    "State reports handled",
                    vec!["4", "8 ms", "2 ms", "3 ms", "\u{2013}"]
                ),
            ]
        );
        assert_eq!(
            table.rows[0].captions,
            ["2 times · mean 9 ms · slowest 9 ms", "0.98 KB written"]
        );
        assert_eq!(
            table.rows[1].captions,
            ["4 times · mean 2 ms · slowest 3 ms"]
        );
        assert_eq!(table.caption, "Last 1 min, by total time");
        assert_eq!(
            table.rows[0].spoken,
            "State saves, 18 ms total, 2 times · mean 9 ms · slowest 9 ms, 0.98 KB written"
        );
    }

    #[test]
    fn work_never_done_in_the_range_is_left_out() {
        let sort = TableSort::by(AppActivityColumn::TotalDuration);
        assert!(app_activity_rows(&[&sample(0)], sort).is_empty());
    }

    #[test]
    fn reports_go_last_by_what_was_written_either_way() {
        let written = TableSort::by(AppActivityColumn::BytesWritten);
        for sort in [written, written.selecting(AppActivityColumn::BytesWritten)] {
            assert_eq!(titles(sort), ["State saves", "State reports handled"]);
        }
        let by_count = TableSort::by(AppActivityColumn::Count);
        assert_eq!(titles(by_count)[0], "State reports handled");
    }
}
