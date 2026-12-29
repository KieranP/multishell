//! A read file's lines as a tab draws them: Unified's rows, Split's two sides, the bar's
//! counts and each changed line's changed words. See docs/design/files/file-tabs.md.

use std::ops::Range;
use std::sync::Arc;

use gpui::SharedString;
use multishell_core::model::review_comment::DiffSide;
use multishell_daemon::{DiffLine, LineKind};
use multishell_highlight::Role;

use super::change_steps::changes;
use super::cut_line::CutLine;
use super::side_spans::{SideHighlighter, highlight_both_sides, highlight_rows};
use super::word_diff::changed_parts_by_line;
use crate::git_state::line_counts::LineCounts;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowKind {
    Context,
    Added,
    Removed,
    /// A split side's row across from a change on the other side.
    Padding,
}

impl RowKind {
    pub(super) fn is_change(self) -> bool {
        self != RowKind::Context
    }
}

/// One drawn row. Ranges are bytes of `text`, which has its tabs expanded and
/// a picture for each character that would break it.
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
    /// its tabs drawn as spaces, a break as its picture, or the line cut.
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

    /// What `search` finds in the line as the file holds it, as far as it is
    /// drawn, placed on the drawn text: a tab is found by a tab.
    pub(super) fn drawn_ranges(
        &self,
        search: impl Fn(&str) -> Vec<Range<usize>>,
    ) -> Vec<Range<usize>> {
        let Some(source) = &self.source else {
            return search(&self.text);
        };
        let cut = CutLine::new(source);
        let found = search(cut.text);
        found.iter().map(|range| cut.drawn_range(range)).collect()
    }

    /// A stretch of the drawn text as the file holds it, so a copy takes its
    /// tabs and the whole of a cut line where it reaches the mark.
    pub(super) fn source_text(&self, drawn: Range<usize>) -> &str {
        let Some(source) = &self.source else {
            return self.text.get(drawn).unwrap_or_default();
        };
        let cut = CutLine::new(source);
        let start = cut.source_offset(drawn.start);
        let end = cut.source_offset(drawn.end).max(start);
        source.get(start..end).unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SplitRows {
    pub(crate) committed: Arc<Vec<DiffRow>>,
    pub(crate) on_disk: Arc<Vec<DiffRow>>,
    changes: Vec<Range<usize>>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FileRows {
    pub(crate) unified: Arc<Vec<DiffRow>>,
    /// `None` where no line changed.
    pub(crate) split: Option<SplitRows>,
    /// Found once, as every draw asks for them.
    unified_changes: Vec<Range<usize>>,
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

    /// The rows find and the arrows work on, in Split the file on disk's side.
    pub(crate) fn searched(&self, is_split: bool) -> &[DiffRow] {
        match (&self.split, is_split) {
            (Some(split), true) => &split.on_disk,
            _ => &self.unified,
        }
    }

    /// Each change's rows, which Split's two sides share.
    pub(crate) fn changes(&self, is_split: bool) -> &[Range<usize>] {
        match (&self.split, is_split) {
            (Some(split), true) => &split.changes,
            _ => &self.unified_changes,
        }
    }
}

fn row_kind(kind: LineKind) -> RowKind {
    match kind {
        LineKind::Added => RowKind::Added,
        LineKind::Context => RowKind::Context,
        LineKind::Removed => RowKind::Removed,
    }
}

impl FileRows {
    pub(crate) fn build(lines: &[DiffLine], marks_staging: bool, has_mode_change: bool) -> Self {
        let cut: Vec<CutLine> = lines.iter().map(|line| CutLine::new(&line.text)).collect();
        let drawn: Vec<(LineKind, &str)> = lines
            .iter()
            .zip(&cut)
            .map(|(line, cut)| (line.kind, cut.text))
            .collect();
        let parts = changed_parts_by_line(&drawn);
        let unified: Vec<DiffRow> = lines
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
                source: (!cut.is_drawn_as_it_is()).then(|| line.text.clone()),
            })
            .collect();
        let counts = LineCounts {
            insertions: unified
                .iter()
                .filter(|row| row.kind == RowKind::Added)
                .count(),
            deletions: unified
                .iter()
                .filter(|row| row.kind == RowKind::Removed)
                .count(),
        };
        let split = (!counts.is_empty()).then(|| split_rows(&unified, &unified));
        FileRows {
            unified_changes: changes(unified.iter().map(|row| row.kind)),
            unified: Arc::new(unified),
            split,
            counts,
            has_mode_change,
            marks_staging,
        }
    }

    /// These rows in the colours of `lines`, which they were built from. Split's left column has
    /// all of its own only where `is_for_split`: a whole parse costs three to seven of a cut one.
    pub(crate) fn colored(
        mut self,
        lines: &[DiffLine],
        is_for_split: bool,
        highlight: &mut SideHighlighter<'_>,
    ) -> FileRows {
        let is_for_split = is_for_split && self.split.is_some();
        let unified = Arc::make_mut(&mut self.unified);
        if is_for_split {
            let committed = highlight_both_sides(lines, unified, highlight);
            self.split = Some(split_rows(&committed, unified));
        } else {
            highlight_rows(lines, unified, highlight);
            self.split = self.split.map(|_| split_rows(unified, unified));
        }
        self
    }

    /// All changes' rule for Split: a file all added or all removed would leave one column blank.
    pub(crate) fn fills_both_columns(&self) -> bool {
        let count = self.unified.len();
        self.split.is_some() && self.counts.insertions < count && self.counts.deletions < count
    }

    /// A file tab's rule for Split: only where there is something to put side
    /// by side, so a new or emptied file stays Unified.
    pub(crate) fn offers_split(&self) -> bool {
        !self.has_mode_change
            && self.split.is_some()
            && self.counts.insertions > 0
            && self.counts.deletions > 0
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
            unified: Arc::new(unified),
            unified_changes: Vec::new(),
            split: None,
            counts: LineCounts::default(),
            has_mode_change: false,
            marks_staging: self.marks_staging,
        }
    }
}

/// Each run of removed lines beside the added run that replaced it, the shorter
/// padded. Both arguments are Unified's rows, each in its own column's colours.
fn split_rows(committed_rows: &[DiffRow], on_disk_rows: &[DiffRow]) -> SplitRows {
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
    for (committed_row, on_disk_row) in committed_rows.iter().zip(on_disk_rows) {
        match on_disk_row.kind {
            RowKind::Added => added.push(on_disk_row.clone()),
            RowKind::Removed => removed.push(committed_row.clone()),
            RowKind::Context | RowKind::Padding => {
                flush(&mut committed, &mut on_disk, &mut removed, &mut added);
                committed.push(committed_row.clone());
                on_disk.push(on_disk_row.clone());
            }
        }
    }
    flush(&mut committed, &mut on_disk, &mut removed, &mut added);
    SplitRows {
        changes: changes(on_disk.iter().map(|row| row.kind)),
        committed: Arc::new(committed),
        on_disk: Arc::new(on_disk),
    }
}

#[cfg(test)]
pub(crate) mod tests;
