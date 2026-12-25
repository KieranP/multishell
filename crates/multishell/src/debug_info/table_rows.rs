//! A debug table as plain values, in the words it is drawn with, each table's
//! own module filling one in.

use super::memory_rows::MemorySource;
use super::metric::DebugSeries;
use super::range::DebugRange;
use super::table_sort::{SortColumn, TableSort};
use crate::debug_tools::ThreadGroup;
use crate::spoken;
use crate::words::t;

pub(super) struct DebugTable<C> {
    pub(super) id: &'static str,
    pub(super) title: String,
    pub(super) caption: String,
    pub(super) sort: TableSort<C>,
    pub(super) headings: Vec<Heading<C>>,
    /// What its columns need, in multiples of the body font size; narrower, each
    /// row's figures go under its name.
    pub(super) columns_width_in_ems: f32,
    /// Whether its names stand clear of a chevron.
    pub(super) has_chevrons: bool,
    pub(super) rows: Vec<TableRow>,
    /// Said in place of rows and headings where it has none.
    pub(super) empty_text: Option<String>,
}

pub(super) enum Heading<C> {
    Title {
        column: C,
        title: String,
        width: ColumnWidth,
    },
    Blank(ColumnWidth),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ColumnWidth {
    /// A share of what the others leave.
    Fills,
    Count,
    Duration,
    Memory,
    MemoryBar,
    /// Its own words', where the row is stacked.
    Fits,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct TableRow {
    pub(super) name: RowName,
    /// The whole row to a screen reader, its figures named.
    pub(super) spoken: String,
    pub(super) level: RowLevel,
    pub(super) disclosure: Disclosure,
    /// After the name, under the headings.
    pub(super) cells: Vec<Cell>,
    /// At the end of the name's line where the row is stacked.
    pub(super) headline: Vec<Cell>,
    /// Under the name where the row is stacked.
    pub(super) captions: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum RowName {
    Plain(String),
    /// After a square in its band's colour on a tile.
    InBand(String, DebugSeries),
    /// In the monospaced face.
    Command(String),
    /// Under a row that is open, an arrow before it past the first level.
    Nested {
        name: String,
        indent_level: usize,
        is_monospaced: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RowLevel {
    Top,
    Total,
    Nested,
    /// Close under the one above, with no rule between them.
    NestedClose,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Disclosure {
    NotExpandable,
    Collapsed(OpenableRow),
    Expanded(OpenableRow),
}

/// A row that opens to list what is under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum OpenableRow {
    Threads(ThreadGroup),
    Memory(MemorySource),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Cell {
    Figure(String, ColumnWidth),
    Words(String),
    /// As a share of the longest; none drawn at zero.
    Bar(f64),
    Blank(ColumnWidth),
}

/// The range a table is over, and what sorts it.
pub(super) fn range_caption<C: SortColumn>(range: DebugRange, sort: TableSort<C>) -> String {
    t!(
        "debug-range-caption",
        range = range.title(),
        sort = sort.column.sort_title()
    )
}

impl<C> Heading<C> {
    pub(super) fn new(column: C, title: String, width: ColumnWidth) -> Heading<C> {
        Heading::Title {
            column,
            title,
            width,
        }
    }
}

impl Disclosure {
    /// What ends a row's spoken text; nothing for one that does not open.
    pub(super) fn spoken(self) -> Option<String> {
        match self {
            Disclosure::NotExpandable => None,
            Disclosure::Collapsed(_) => Some(spoken::disclosure(false)),
            Disclosure::Expanded(_) => Some(spoken::disclosure(true)),
        }
    }

    pub(super) fn of(row: OpenableRow, is_expanded: bool) -> Disclosure {
        if is_expanded {
            Disclosure::Expanded(row)
        } else {
            Disclosure::Collapsed(row)
        }
    }
}

#[cfg(test)]
impl TableRow {
    pub(super) fn name_for_test(&self) -> &str {
        match &self.name {
            RowName::Plain(name) | RowName::InBand(name, _) | RowName::Command(name) => name,
            RowName::Nested { name, .. } => name,
        }
    }

    pub(super) fn cell_texts_for_test(&self) -> Vec<&str> {
        self.cells
            .iter()
            .filter_map(|cell| match cell {
                Cell::Figure(text, _) | Cell::Words(text) => Some(text.as_str()),
                Cell::Bar(_) | Cell::Blank(_) => None,
            })
            .collect()
    }
}
