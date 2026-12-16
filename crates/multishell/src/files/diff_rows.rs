//! A read file's lines as a file tab draws them: Unified's rows, Split's two
//! sides, the bar's counts and each changed line's changed words. See
//! Docs/design/files/file-tabs.md.

use std::ops::Range;
use std::sync::Arc;

use gpui::SharedString;
use multishell_core::model::review_comment::DiffSide;
use multishell_daemon::{DiffLine, LineKind};
use multishell_highlight::Role;

use super::side_spans::{SideHighlighter, highlight_rows};
use super::word_diff::{RunSide, changed_parts_by_line};

/// A 1 MiB file can be one line; past this a line is cut for drawing.
pub(crate) const LINE_CHARACTER_LIMIT: usize = 10_000;
/// Columns a tab advances to, as GPUI draws a tab as one narrow glyph.
const TAB_WIDTH: usize = 4;
const CUT_MARK: &str = "…";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowKind {
    Context,
    Added,
    Removed,
    /// A split side's row across from a change on the other side.
    Padding,
}

impl RowKind {
    pub(crate) fn is_change(self) -> bool {
        self != RowKind::Context
    }
}

/// One drawn row. Ranges are bytes of `text`, which has its tabs expanded.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DiffRow {
    pub(crate) kind: RowKind,
    pub(crate) old_number: Option<u32>,
    pub(crate) new_number: Option<u32>,
    pub(crate) text: SharedString,
    pub(crate) is_staged: bool,
    pub(crate) changed_parts: Vec<Range<usize>>,
    pub(crate) spans: Vec<(Range<usize>, Role)>,
    /// The line as the file holds it, kept only where `text` differs from it:
    /// its tabs drawn as spaces, or the line cut.
    pub(crate) source: Option<String>,
}

impl DiffRow {
    fn padding() -> DiffRow {
        DiffRow {
            kind: RowKind::Padding,
            old_number: None,
            new_number: None,
            text: SharedString::default(),
            is_staged: false,
            changed_parts: Vec::new(),
            spans: Vec::new(),
            source: None,
        }
    }

    /// Whether the line is in that side's text.
    pub(crate) fn is_on(&self, side: DiffSide) -> bool {
        match self.kind {
            RowKind::Context => true,
            RowKind::Added => side == DiffSide::OnDisk,
            RowKind::Removed => side == DiffSide::Committed,
            RowKind::Padding => false,
        }
    }

    pub(crate) fn number_on(&self, side: DiffSide) -> Option<u32> {
        match side {
            DiffSide::Committed => self.old_number,
            DiffSide::OnDisk => self.new_number,
        }
    }

    /// The whole line as the file holds it.
    pub(crate) fn line(&self) -> &str {
        self.source.as_deref().unwrap_or(&self.text)
    }

    /// Where byte `offset` of the line as the file holds it is drawn.
    pub(crate) fn drawn_offset(&self, offset: usize) -> usize {
        match &self.source {
            Some(source) => CutLine::new(source).drawn_offset(offset),
            None => offset,
        }
    }

    /// A stretch of the drawn text as the file holds it, so a copy takes its
    /// tabs and the whole of a cut line where it reaches the mark.
    pub(crate) fn source_text(&self, drawn: Range<usize>) -> &str {
        let Some(source) = &self.source else {
            return self.text.get(drawn).unwrap_or_default();
        };
        let cut = CutLine::new(source);
        let start = cut.source_offset(drawn.start);
        let end = cut.source_offset(drawn.end).max(start);
        source.get(start..end).unwrap_or_default()
    }
}

/// Lines added and removed, as the bar counts them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LineCounts {
    pub(crate) added: usize,
    pub(crate) removed: usize,
}

impl LineCounts {
    pub(crate) fn is_empty(self) -> bool {
        self.added == 0 && self.removed == 0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SplitRows {
    pub(crate) committed: Vec<DiffRow>,
    pub(crate) on_disk: Vec<DiffRow>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FileRows {
    pub(crate) unified: Vec<DiffRow>,
    /// `None` where no line changed.
    pub(crate) split: Option<SplitRows>,
    pub(crate) counts: LineCounts,
    pub(crate) has_mode_change: bool,
    pub(crate) marks_staging: bool,
}

impl FileRows {
    /// The text's bytes, which the split's rows share.
    pub(crate) fn text_memory(&self) -> u64 {
        self.unified
            .iter()
            .map(|row| row.text.len() + row.source.as_ref().map_or(0, String::len))
            .sum::<usize>() as u64
    }
}

/// A line cut to the limit, with where its tabs were, so a range found in
/// it can be moved onto the drawn text.
pub(crate) struct CutLine {
    pub(crate) text: String,
    tabs: Vec<usize>,
    is_cut: bool,
    whole_length: usize,
}

impl CutLine {
    pub(crate) fn new(whole: &str) -> CutLine {
        let end = whole
            .char_indices()
            .nth(LINE_CHARACTER_LIMIT)
            .map_or(whole.len(), |(offset, _)| offset);
        let text = whole.get(..end).unwrap_or(whole).to_owned();
        let tabs = text.match_indices('\t').map(|(offset, _)| offset).collect();
        CutLine {
            is_cut: end < whole.len(),
            text,
            tabs,
            whole_length: whole.len(),
        }
    }

    /// Each tab is `TAB_WIDTH` spaces drawn.
    pub(crate) fn drawn_offset(&self, offset: usize) -> usize {
        let tabs_before = self.tabs.partition_point(|tab| *tab < offset);
        offset + tabs_before * (TAB_WIDTH - 1)
    }

    pub(crate) fn drawn_range(&self, range: &Range<usize>) -> Range<usize> {
        self.drawn_offset(range.start)..self.drawn_offset(range.end)
    }

    /// `drawn_offset` undone: a place among a tab's spaces goes to the nearer
    /// side of the tab, and one past the cut to the end of the whole line.
    fn source_offset(&self, drawn: usize) -> usize {
        let mut widened = 0;
        for tab in &self.tabs {
            let tab_start = tab + widened;
            if drawn <= tab_start {
                break;
            }
            if drawn < tab_start + TAB_WIDTH {
                return if (drawn - tab_start) * 2 < TAB_WIDTH {
                    *tab
                } else {
                    tab + 1
                };
            }
            widened += TAB_WIDTH - 1;
        }
        let offset = drawn - widened;
        if offset > self.text.len() {
            self.whole_length
        } else {
            offset
        }
    }

    fn drawn_text(&self) -> String {
        let mut drawn = self.text.replace('\t', &" ".repeat(TAB_WIDTH));
        if self.is_cut {
            drawn.push_str(CUT_MARK);
        }
        drawn
    }
}

/// A piece of a line as its row draws it, for find, which reads the rows.
pub(crate) fn as_drawn(text: &str) -> String {
    CutLine::new(text).drawn_text()
}

fn row_kind(kind: LineKind) -> RowKind {
    match kind {
        LineKind::Added => RowKind::Added,
        LineKind::Context => RowKind::Context,
        LineKind::Removed => RowKind::Removed,
    }
}

impl FileRows {
    pub(crate) fn build(
        lines: &[DiffLine],
        marks_staging: bool,
        has_mode_change: bool,
        highlight: &mut SideHighlighter<'_>,
    ) -> Self {
        let cut: Vec<CutLine> = lines.iter().map(|line| CutLine::new(&line.text)).collect();
        let sides: Vec<(RunSide, &str)> = lines
            .iter()
            .zip(&cut)
            .map(|(line, cut)| {
                let side = match line.kind {
                    LineKind::Removed => RunSide::Removed,
                    LineKind::Added => RunSide::Added,
                    LineKind::Context => RunSide::Other,
                };
                (side, cut.text.as_str())
            })
            .collect();
        let parts = changed_parts_by_line(&sides);
        let mut unified: Vec<DiffRow> = lines
            .iter()
            .zip(&cut)
            .enumerate()
            .map(|(index, (line, cut))| DiffRow {
                kind: row_kind(line.kind),
                old_number: line.old_number,
                new_number: line.new_number,
                text: cut.drawn_text().into(),
                is_staged: line.is_staged,
                changed_parts: parts
                    .get(index)
                    .map(|parts| parts.iter().map(|part| cut.drawn_range(part)).collect())
                    .unwrap_or_default(),
                spans: Vec::new(),
                source: (cut.is_cut || !cut.tabs.is_empty()).then(|| line.text.clone()),
            })
            .collect();
        highlight_rows(lines, &mut unified, highlight);
        let counts = LineCounts {
            added: unified
                .iter()
                .filter(|row| row.kind == RowKind::Added)
                .count(),
            removed: unified
                .iter()
                .filter(|row| row.kind == RowKind::Removed)
                .count(),
        };
        let split = (!counts.is_empty()).then(|| split_rows(&unified));
        FileRows {
            unified,
            split,
            counts,
            has_mode_change,
            marks_staging,
        }
    }

    /// Only where there is something to put side by side, so a new or
    /// emptied file stays Unified.
    pub(crate) fn offers_split(&self) -> bool {
        !self.has_mode_change
            && self.split.is_some()
            && self.counts.added > 0
            && self.counts.removed > 0
    }

    /// What a tab keeps showing once its file is deleted; `None` where these
    /// rows hold only the committed text, or none.
    pub(crate) fn kept_once_gone(self: &Arc<Self>) -> Option<Arc<FileRows>> {
        if self.unified.iter().all(|row| row.kind == RowKind::Removed) {
            return None;
        }
        let is_unmarked = self.counts.is_empty() && !self.has_mode_change;
        Some(if is_unmarked {
            self.clone()
        } else {
            Arc::new(self.last_text_on_disk())
        })
    }

    /// The file as it last stood on disk, every change unmarked.
    fn last_text_on_disk(&self) -> FileRows {
        let mut number = 0;
        let unified = self
            .unified
            .iter()
            .filter(|row| row.kind != RowKind::Removed)
            .map(|row| {
                number += 1;
                DiffRow {
                    kind: RowKind::Context,
                    old_number: None,
                    new_number: Some(number),
                    is_staged: false,
                    changed_parts: Vec::new(),
                    ..row.clone()
                }
            })
            .collect();
        FileRows {
            unified,
            split: None,
            counts: LineCounts::default(),
            has_mode_change: false,
            marks_staging: self.marks_staging,
        }
    }
}

/// Each run of removed lines beside the added run that replaced it, the
/// shorter padded.
fn split_rows(unified: &[DiffRow]) -> SplitRows {
    let mut committed = Vec::new();
    let mut on_disk = Vec::new();
    let mut removed: Vec<DiffRow> = Vec::new();
    let mut added: Vec<DiffRow> = Vec::new();
    let flush = |committed: &mut Vec<DiffRow>,
                 on_disk: &mut Vec<DiffRow>,
                 removed: &mut Vec<DiffRow>,
                 added: &mut Vec<DiffRow>| {
        let rows = removed.len().max(added.len());
        let (removed_count, added_count) = (removed.len(), added.len());
        committed.append(removed);
        committed.extend((removed_count..rows).map(|_| DiffRow::padding()));
        on_disk.append(added);
        on_disk.extend((added_count..rows).map(|_| DiffRow::padding()));
    };
    for row in unified {
        match row.kind {
            RowKind::Added => added.push(row.clone()),
            RowKind::Removed => removed.push(row.clone()),
            RowKind::Context | RowKind::Padding => {
                flush(&mut committed, &mut on_disk, &mut removed, &mut added);
                committed.push(row.clone());
                on_disk.push(row.clone());
            }
        }
    }
    flush(&mut committed, &mut on_disk, &mut removed, &mut added);
    SplitRows { committed, on_disk }
}

#[cfg(test)]
pub(crate) mod tests;
