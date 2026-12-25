//! Memory Breakdown: the app, each tab with a live shell and what no tab runs,
//! each opening to what it holds, then the total.

use std::collections::HashSet;

use multishell_core::model::tabs::TabId;

use super::figure_text::{self, no_value};
use super::process_tree::{ProcessRow, process_rows};
use super::table_rows::{
    Cell, ColumnWidth, DebugTable, Disclosure, Heading, OpenableRow, RowLevel, RowName, TableRow,
};
use super::table_sort::{SortColumn, SortKey, SortedRow, TableSort};
use crate::debug_tools::{AppPart, MemoryTable, TabMemory};
use crate::words::t;

const COLUMNS_WIDTH_IN_EMS: f32 = 47.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MemoryColumn {
    Name,
    Worktree,
    ProcessCount,
    SelfMemory,
    TotalMemory,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum MemorySource {
    App,
    Tab(TabId),
    OtherProcesses,
}

/// A figure with no reading is `None`: the processes of a tab whose shell runs
/// elsewhere, or started since the last sample, are unknown rather than none.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct MemoryRow {
    source: MemorySource,
    title: String,
    /// A tab's worktree, or what Other processes counts.
    subtitle: String,
    process_count: Option<usize>,
    self_memory: Option<u64>,
    total_memory: Option<u64>,
    nested: Vec<NestedMemory>,
}

/// A part of the app, a tab's terminal or a process.
#[derive(Clone, Debug, PartialEq)]
struct NestedMemory {
    name: String,
    kind: NestedKind,
    indent_level: usize,
    self_memory: u64,
    total_memory: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NestedKind {
    Terminal,
    AppPart,
    Process {
        depth: usize,
        runs_in_terminal: bool,
    },
}

impl SortColumn for MemoryColumn {
    fn sorts_ascending_first(self) -> bool {
        matches!(self, MemoryColumn::Name | MemoryColumn::Worktree)
    }

    fn sort_title(self) -> String {
        match self {
            MemoryColumn::Name => t!("debug-sort-tab"),
            MemoryColumn::Worktree => t!("debug-sort-worktree"),
            MemoryColumn::ProcessCount => t!("debug-sort-process-count"),
            MemoryColumn::SelfMemory => t!("debug-sort-self-memory"),
            MemoryColumn::TotalMemory => t!("debug-sort-total-memory"),
        }
    }
}

impl SortedRow<MemoryColumn> for MemoryRow {
    /// Its source after the title, as two tabs can share one.
    fn sort_name(&self) -> String {
        format!("{}\0{:?}", self.title, self.source)
    }

    fn sort_key(&self, column: MemoryColumn) -> Option<SortKey> {
        let figure = match column {
            MemoryColumn::Name => return Some(SortKey::Text(self.title.clone())),
            MemoryColumn::Worktree => {
                return matches!(self.source, MemorySource::Tab(_))
                    .then(|| SortKey::Text(self.subtitle.clone()));
            }
            MemoryColumn::ProcessCount => self.process_count? as f64,
            MemoryColumn::SelfMemory => self.self_memory? as f64,
            MemoryColumn::TotalMemory => self.total_memory? as f64,
        };
        Some(SortKey::Number(figure))
    }
}

/// All but the total, which stays last however the rest are sorted.
pub(super) fn memory_rows(table: &MemoryTable, sort: TableSort<MemoryColumn>) -> Vec<MemoryRow> {
    let app_memory = table.app_memory_outside_terminals();
    let app = MemoryRow {
        source: MemorySource::App,
        title: t!("debug-app-row"),
        subtitle: String::new(),
        process_count: Some(1),
        self_memory: app_memory,
        total_memory: app_memory,
        nested: app_parts(table),
    };
    let mut rows = vec![app];
    rows.extend(table.tabs.iter().map(tab_row));
    if !table.unattributed.is_empty() {
        let processes = process_rows(&table.unattributed);
        rows.push(MemoryRow {
            source: MemorySource::OtherProcesses,
            title: t!("debug-other-processes-row"),
            subtitle: t!("debug-other-processes-subtitle"),
            process_count: Some(processes.len()),
            self_memory: Some(memory_at_top(&processes)),
            total_memory: Some(memory_of_all(&processes)),
            nested: nested_processes(processes, false),
        });
    }
    sort.sort(&mut rows);
    rows
}

fn tab_row(tab: &TabMemory) -> MemoryRow {
    let processes = process_rows(&tab.processes);
    let is_placed = !processes.is_empty();
    let total_memory = tab.total_memory();
    let terminal = tab.terminal_memory.map(|memory| NestedMemory {
        name: t!("debug-terminal-row"),
        kind: NestedKind::Terminal,
        indent_level: 0,
        self_memory: memory,
        total_memory: total_memory.unwrap_or(memory),
    });
    MemoryRow {
        source: MemorySource::Tab(tab.id),
        title: tab.title.clone(),
        subtitle: tab.location.clone(),
        process_count: is_placed.then_some(processes.len()),
        self_memory: if is_placed {
            Some(tab.terminal_memory.unwrap_or(0) + memory_at_top(&processes))
        } else {
            tab.terminal_memory
        },
        total_memory,
        nested: {
            let runs_in_terminal = terminal.is_some();
            terminal
                .into_iter()
                .chain(nested_processes(processes, runs_in_terminal))
                .collect()
        },
    }
}

/// The shells, before what they started.
fn memory_at_top(processes: &[ProcessRow]) -> u64 {
    processes
        .iter()
        .filter(|process| process.depth == 0)
        .map(|process| process.self_memory)
        .sum()
}

fn memory_of_all(processes: &[ProcessRow]) -> u64 {
    processes.iter().map(|process| process.self_memory).sum()
}

/// Under the row of the terminal they run in, where there is one.
fn nested_processes(processes: Vec<ProcessRow>, runs_in_terminal: bool) -> Vec<NestedMemory> {
    processes
        .into_iter()
        .map(|process| NestedMemory {
            name: process.name,
            kind: NestedKind::Process {
                depth: process.depth,
                runs_in_terminal,
            },
            indent_level: usize::from(runs_in_terminal) + process.depth,
            self_memory: process.self_memory,
            total_memory: process.total_memory,
        })
        .collect()
}

/// The file tabs go under the heap, which holds their text.
fn app_parts(table: &MemoryTable) -> Vec<NestedMemory> {
    let parts = table.app_parts();
    let memory_of = |wanted| {
        parts
            .iter()
            .find(|(part, _)| *part == wanted)
            .map(|it| it.1)
    };
    let has_heap = memory_of(AppPart::HeapInUse).is_some();
    let file_tabs = memory_of(AppPart::FileTabs).unwrap_or(0);
    parts
        .iter()
        .map(|&(part, memory)| {
            let (name, indent_level, under) = match part {
                AppPart::Gpu => (t!("debug-app-part-gpu"), 0, 0),
                AppPart::HeapInUse => (t!("debug-app-part-heap-in-use"), 0, file_tabs),
                AppPart::FreedHeap => (t!("debug-app-part-freed-heap"), 0, 0),
                AppPart::FileTabs => {
                    let name = t!("debug-app-part-file-tabs", count = table.file_tab_count());
                    (name, usize::from(has_heap), 0)
                }
                AppPart::LibrariesAndOther => (t!("debug-app-part-libraries-and-other"), 0, 0),
            };
            NestedMemory {
                name,
                kind: NestedKind::AppPart,
                indent_level,
                self_memory: memory,
                total_memory: memory + under,
            }
        })
        .collect()
}

impl MemoryRow {
    fn drawn(&self, heaviest: u64, expanded: &HashSet<OpenableRow>) -> TableRow {
        let key = OpenableRow::Memory(self.source);
        let total = memory_or_dash(self.total_memory);
        let bar = self.total_memory.unwrap_or(0) as f64 / heaviest as f64;
        let disclosure = if self.nested.is_empty() {
            Disclosure::NotExpandable
        } else {
            Disclosure::of(key, expanded.contains(&key))
        };
        TableRow {
            name: RowName::Plain(self.title.clone()),
            spoken: self.spoken(&total, disclosure),
            level: RowLevel::Top,
            disclosure,
            cells: vec![
                Cell::Words(self.subtitle.clone()),
                Cell::Figure(
                    self.process_count
                        .map_or_else(no_value, |count| count.to_string()),
                    ColumnWidth::Count,
                ),
                Cell::Figure(memory_or_dash(self.self_memory), ColumnWidth::Memory),
                Cell::Bar(bar),
                Cell::Figure(total.clone(), ColumnWidth::Memory),
            ],
            headline: vec![Cell::Bar(bar), Cell::Figure(total, ColumnWidth::Memory)],
            captions: self.stacked_caption().into_iter().collect(),
        }
    }

    fn spoken(&self, total: &str, disclosure: Disclosure) -> String {
        let parts = [
            Some(self.title.clone()),
            (!self.subtitle.is_empty()).then(|| self.subtitle.clone()),
            self.process_count
                .map(|count| t!("debug-process-count", count = count)),
            self.self_memory
                .map(|memory| t!("spoken-self-memory", memory = figure_text::memory(memory))),
            Some(t!("spoken-total", figure = total)),
            disclosure.spoken(),
        ];
        parts.into_iter().flatten().collect::<Vec<_>>().join(", ")
    }

    fn stacked_caption(&self) -> Option<String> {
        let has_subtitle = !self.subtitle.is_empty();
        let Some((count, memory)) = self.process_count.zip(self.self_memory) else {
            return has_subtitle.then(|| self.subtitle.clone());
        };
        let count = t!("debug-process-count", count = count);
        let memory = figure_text::memory(memory);
        Some(if has_subtitle {
            t!(
                "debug-subtitle-count-and-self",
                subtitle = self.subtitle.clone(),
                count = count,
                memory = memory
            )
        } else {
            t!("debug-count-and-self", count = count, memory = memory)
        })
    }
}

impl NestedMemory {
    fn drawn(&self) -> TableRow {
        let own = figure_text::memory(self.self_memory);
        let total = figure_text::memory(self.total_memory);
        let spoken = [
            Some(self.name.clone()),
            self.spoken_place(),
            Some(t!("spoken-self-memory", memory = own.clone())),
            Some(t!("spoken-total", figure = total.clone())),
        ];
        let summary = if self.total_memory == self.self_memory {
            total.clone()
        } else {
            t!(
                "debug-self-of-total",
                own = own.clone(),
                total = total.clone()
            )
        };
        TableRow {
            name: RowName::Nested {
                name: self.name.clone(),
                indent_level: self.indent_level,
                is_monospaced: matches!(self.kind, NestedKind::Process { .. }),
            },
            spoken: spoken.into_iter().flatten().collect::<Vec<_>>().join(", "),
            level: RowLevel::NestedClose,
            disclosure: Disclosure::NotExpandable,
            cells: vec![
                Cell::Blank(ColumnWidth::Count),
                Cell::Figure(own, ColumnWidth::Memory),
                Cell::Blank(ColumnWidth::MemoryBar),
                Cell::Figure(total, ColumnWidth::Memory),
            ],
            headline: vec![Cell::Figure(summary, ColumnWidth::Fits)],
            captions: Vec::new(),
        }
    }
}

impl NestedMemory {
    /// What its indent and arrow show.
    fn spoken_place(&self) -> Option<String> {
        match self.kind {
            NestedKind::AppPart if self.indent_level > 0 => Some(t!("spoken-part-of-row-above")),
            NestedKind::Process { depth, .. } if depth > 0 => {
                Some(t!("spoken-tree-depth", depth = depth))
            }
            NestedKind::Process {
                runs_in_terminal: true,
                ..
            } => Some(t!("spoken-runs-in-terminal")),
            _ => None,
        }
    }
}

fn memory_or_dash(memory: Option<u64>) -> String {
    memory.map_or_else(no_value, figure_text::memory)
}

fn total_row(total_memory: Option<u64>) -> TableRow {
    let name = t!("debug-total-row");
    let total = memory_or_dash(total_memory);
    let spoken_total = t!("spoken-total", figure = total.clone());
    let total = Cell::Figure(total, ColumnWidth::Memory);
    TableRow {
        spoken: t!("spoken-named", first = name.clone(), second = spoken_total),
        name: RowName::Plain(name),
        level: RowLevel::Total,
        disclosure: Disclosure::NotExpandable,
        cells: vec![
            Cell::Words(String::new()),
            Cell::Blank(ColumnWidth::Count),
            Cell::Blank(ColumnWidth::Memory),
            Cell::Blank(ColumnWidth::MemoryBar),
            total.clone(),
        ],
        headline: vec![Cell::Blank(ColumnWidth::MemoryBar), total],
        captions: Vec::new(),
    }
}

/// `total_memory` as measured, which the rows' own sum can pass.
pub(super) fn memory_breakdown(
    rows: &[MemoryRow],
    total_memory: Option<u64>,
    sort: TableSort<MemoryColumn>,
    expanded: &HashSet<OpenableRow>,
) -> DebugTable<MemoryColumn> {
    let heaviest = rows
        .iter()
        .filter_map(|row| row.total_memory)
        .fold(1, u64::max);
    let mut drawn = Vec::new();
    for row in rows {
        let top = row.drawn(heaviest, expanded);
        let is_expanded = matches!(top.disclosure, Disclosure::Expanded(_));
        drawn.push(top);
        if is_expanded {
            drawn.extend(row.nested.iter().map(NestedMemory::drawn));
        }
    }
    drawn.push(total_row(total_memory));
    let heading = Heading::new;
    DebugTable {
        id: "memory-breakdown",
        title: t!("debug-memory-breakdown"),
        caption: t!(
            "debug-memory-breakdown-caption",
            sort = sort.column.sort_title()
        ),
        sort,
        headings: vec![
            heading(
                MemoryColumn::Name,
                t!("debug-column-tab"),
                ColumnWidth::Fills,
            ),
            heading(
                MemoryColumn::Worktree,
                t!("debug-column-worktree"),
                ColumnWidth::Fills,
            ),
            heading(
                MemoryColumn::ProcessCount,
                t!("debug-column-processes"),
                ColumnWidth::Count,
            ),
            heading(
                MemoryColumn::SelfMemory,
                t!("debug-column-self"),
                ColumnWidth::Memory,
            ),
            Heading::Blank(ColumnWidth::MemoryBar),
            heading(
                MemoryColumn::TotalMemory,
                t!("debug-column-total"),
                ColumnWidth::Memory,
            ),
        ],
        columns_width_in_ems: COLUMNS_WIDTH_IN_EMS,
        has_chevrons: true,
        rows: drawn,
        empty_text: None,
    }
}

#[cfg(test)]
mod tests {
    use multishell_platform::resource_usage::{FootprintParts, HeapMemory, ProcessUsage};

    use super::*;
    use crate::debug_tools::tests::{FileTabMemory, tab, table, weighing};

    fn by_total() -> TableSort<MemoryColumn> {
        TableSort::by(MemoryColumn::TotalMemory)
    }

    fn drawn(table: &MemoryTable, sort: TableSort<MemoryColumn>) -> DebugTable<MemoryColumn> {
        let rows = memory_rows(table, sort);
        let expanded = rows
            .iter()
            .map(|row| OpenableRow::Memory(row.source))
            .collect();
        memory_breakdown(&rows, table.total_memory(), sort, &expanded)
    }

    fn lines(table: &DebugTable<MemoryColumn>) -> Vec<String> {
        table
            .rows
            .iter()
            .map(|row| {
                let indent = match &row.name {
                    RowName::Nested { indent_level, .. } => "  ".repeat(indent_level + 1),
                    _ => String::new(),
                };
                let cells = row.cell_texts_for_test().join("|");
                format!("{indent}{}: {cells}", row.name_for_test())
            })
            .collect()
    }

    fn shell_running_an_agent() -> Vec<ProcessUsage> {
        vec![
            ProcessUsage {
                parent: 1,
                ..weighing(2, 70)
            },
            weighing(1, 5),
        ]
    }

    #[test]
    fn every_row_opens_to_what_it_holds_and_the_total_is_last() {
        let memory = table(
            900,
            vec![tab("Claude", Some(100), shell_running_an_agent())],
            FileTabMemory {
                tab_count: 2,
                content_memory: 50,
            },
            FootprintParts {
                gpu: Some(300),
                heap: Some(HeapMemory {
                    held: 400,
                    in_use: 320,
                }),
            },
        );
        let table = drawn(&memory, by_total());
        assert_eq!(
            lines(&table),
            [
                "Multishell: |1|800 bytes|800 bytes",
                "  GPU: 300 bytes|300 bytes",
                "  Heap in use: 270 bytes|320 bytes",
                "    File tabs, 2 open, estimated: 50 bytes|50 bytes",
                "  Freed heap malloc keeps: 80 bytes|80 bytes",
                "  Libraries, stacks and other: 100 bytes|100 bytes",
                "Claude: demo / main|2|105 bytes|175 bytes",
                "  Terminal: 100 bytes|175 bytes",
                "    p1: 5 bytes|75 bytes",
                "      p2: 70 bytes|70 bytes",
                "Other processes: Git runs, hooks and panes not matched to a tab|2|25 bytes|25 bytes",
                "  p9: 20 bytes|20 bytes",
                "  p8: 5 bytes|5 bytes",
                "Total, app and child processes: |0.98 KB",
            ]
        );
        assert_eq!(
            table.caption,
            "By total memory; Self and Total count RAM and GPU memory together"
        );
        assert!(table.rows[0].cells.contains(&Cell::Bar(1.0)));
        let spoken: Vec<_> = table.rows.iter().map(|row| row.spoken.as_str()).collect();
        assert_eq!(
            [0, 1, 3, 6, 7, 8, 9, 11, 13].map(|row| spoken[row]),
            [
                "Multishell, 1 process, 800 bytes self, 800 bytes total, expanded",
                "GPU, 300 bytes self, 300 bytes total",
                "File tabs, 2 open, estimated, part of the row above, 50 bytes self, 50 bytes total",
                "Claude, demo / main, 2 processes, 105 bytes self, 175 bytes total, expanded",
                "Terminal, 100 bytes self, 175 bytes total",
                "p1, runs in the terminal above, 5 bytes self, 75 bytes total",
                "p2, started by the process above, 1 deep, 70 bytes self, 70 bytes total",
                "p9, 20 bytes self, 20 bytes total",
                "Total, app and child processes, 0.98 KB total",
            ]
        );
    }

    #[test]
    fn a_tab_whose_processes_are_not_known_shows_its_terminal_alone_or_dashes() {
        let memory = table(
            900,
            vec![tab("away", Some(30), vec![]), tab("new", None, vec![])],
            FileTabMemory::default(),
            FootprintParts::default(),
        );
        let table = drawn(&memory, by_total());
        let lines = lines(&table);
        assert!(lines.contains(&"away: demo / main|\u{2013}|30 bytes|30 bytes".to_owned()));
        assert!(lines.contains(&"  Terminal: 30 bytes|30 bytes".to_owned()));
        let unknown = "new: demo / main|\u{2013}|\u{2013}|\u{2013}";
        assert!(lines.contains(&unknown.to_owned()));
        assert_eq!(table.rows[0].disclosure, Disclosure::NotExpandable);
        let spoken = |name: &str| {
            let row = table.rows.iter().find(|row| row.name_for_test() == name);
            row.unwrap().spoken.clone()
        };
        assert_eq!(
            spoken("away"),
            "away, demo / main, 30 bytes self, 30 bytes total, expanded"
        );
        assert_eq!(spoken("new"), "new, demo / main, \u{2013} total");
    }

    #[test]
    fn shells_stand_at_the_top_where_no_terminal_was_read() {
        let row = tab_row(&tab("a", None, shell_running_an_agent()));
        let levels: Vec<_> = row.nested.iter().map(|it| it.indent_level).collect();
        assert_eq!(levels, [0, 1]);
        assert_eq!((row.self_memory, row.total_memory), (Some(5), Some(75)));
    }

    #[test]
    fn the_total_stays_last_and_a_row_with_no_worktree_goes_after_the_tabs_by_it() {
        let memory = table(
            900,
            vec![tab("b", Some(30), vec![]), tab("a", Some(20), vec![])],
            FileTabMemory::default(),
            FootprintParts::default(),
        );
        let names = |sort| -> Vec<String> {
            let expanded = HashSet::new();
            let rows = memory_rows(&memory, sort);
            memory_breakdown(&rows, None, sort, &expanded)
                .rows
                .iter()
                .map(|row| row.name_for_test().to_owned())
                .collect()
        };
        let (app, other) = ("Multishell", "Other processes");
        let total = "Total, app and child processes";
        assert_eq!(names(by_total()), [app, "b", other, "a", total]);
        let by_worktree = TableSort::by(MemoryColumn::Worktree);
        assert_eq!(names(by_worktree), ["a", "b", app, other, total]);
        let by_name = TableSort::by(MemoryColumn::Name);
        assert_eq!(names(by_name), ["a", "b", app, other, total]);
    }

    #[test]
    fn a_stacked_row_says_its_worktree_count_and_self_and_its_share_of_the_whole() {
        let memory = table(
            900,
            vec![tab("Claude", Some(100), shell_running_an_agent())],
            FileTabMemory::default(),
            FootprintParts::default(),
        );
        let rows = drawn(&memory, by_total()).rows;
        assert_eq!(rows[0].captions, ["1 process · 800 bytes self"]);
        assert_eq!(
            rows[1].captions,
            ["demo / main · 2 processes · 105 bytes self"]
        );
        assert_eq!(
            rows[2].headline,
            [Cell::Figure(
                "100 bytes self of 175 bytes".to_owned(),
                ColumnWidth::Fits
            )]
        );
        assert_eq!(
            rows[4].headline,
            [Cell::Figure("70 bytes".to_owned(), ColumnWidth::Fits)]
        );
    }
}
