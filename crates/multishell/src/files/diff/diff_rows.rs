//! A read file's lines as a file tab draws them: Unified's rows, Split's two sides, the bar's
//! counts and each changed line's changed words. See docs/design/files/file-tabs.md.

use std::ops::Range;
use std::sync::Arc;

use gpui::SharedString;
use multishell_core::model::review_comment::DiffSide;
use multishell_daemon::{DiffLine, LineKind};
use multishell_highlight::Role;

use super::change_steps::changes;
use super::side_spans::{SideHighlighter, highlight_both_sides, highlight_rows};
use super::word_diff::{RunSide, changed_parts_by_line};

/// A 1 MiB file can be one line; past this a line is cut for drawing.
pub(super) const LINE_CHARACTER_LIMIT: usize = 10_000;
/// A tab at a stop is drawn as spaces, GPUI drawing it as one narrow glyph, and past one as those
/// left to the next.
const TAB_SPACES: &str = "    ";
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

/// A line cut to the limit, with each character its row draws as other text, so
/// a range found in it can be moved onto the drawn text.
pub(super) struct CutLine<'line> {
    pub(crate) text: &'line str,
    redrawn: Vec<Redrawn>,
    whole_length: usize,
}

struct Redrawn {
    source: Range<usize>,
    drawn_start: usize,
    drawn_as: &'static str,
}

impl Redrawn {
    fn drawn_end(&self) -> usize {
        self.drawn_start + self.drawn_as.len()
    }
}

/// A character that would break its line, as a picture; git splits lines at
/// `\n` alone, so these sit inside one row.
fn break_picture(character: char) -> Option<&'static str> {
    Some(match character {
        '\r' => "␍",
        '\u{b}' => "␋",
        '\u{c}' => "␌",
        '\u{85}' => "␤",
        '\u{2028}' => "⏎",
        '\u{2029}' => "¶",
        _ => return None,
    })
}

impl<'line> CutLine<'line> {
    pub(crate) fn new(whole: &'line str) -> CutLine<'line> {
        let end = if whole.len() <= LINE_CHARACTER_LIMIT {
            None
        } else {
            whole.char_indices().nth(LINE_CHARACTER_LIMIT)
        };
        let text = end
            .and_then(|(offset, _)| whole.get(..offset))
            .unwrap_or(whole);
        CutLine {
            text,
            redrawn: redrawn_characters(text),
            whole_length: whole.len(),
        }
    }

    fn is_cut(&self) -> bool {
        self.text.len() < self.whole_length
    }

    fn is_drawn_as_it_is(&self) -> bool {
        !self.is_cut() && self.redrawn.is_empty()
    }

    pub(crate) fn drawn_offset(&self, offset: usize) -> usize {
        let passed = self.redrawn.partition_point(|it| it.source.end <= offset);
        match self.redrawn.get(..passed).and_then(<[Redrawn]>::last) {
            Some(last) => last.drawn_end() + offset - last.source.end,
            None => offset,
        }
    }

    pub(super) fn drawn_range(&self, range: &Range<usize>) -> Range<usize> {
        self.drawn_offset(range.start)..self.drawn_offset(range.end)
    }

    /// `drawn_offset` undone: a place among a tab's spaces goes to the nearer
    /// side of the tab, and one past the cut to the end of the whole line.
    fn source_offset(&self, drawn: usize) -> usize {
        let reached = self.redrawn.partition_point(|it| it.drawn_start < drawn);
        let offset = match self.redrawn.get(..reached).and_then(<[Redrawn]>::last) {
            None => drawn,
            Some(last) if drawn < last.drawn_end() => {
                let is_nearer_the_start = (drawn - last.drawn_start) * 2 < last.drawn_as.len();
                return if is_nearer_the_start {
                    last.source.start
                } else {
                    last.source.end
                };
            }
            Some(last) => last.source.end + drawn - last.drawn_end(),
        };
        if offset > self.text.len() {
            self.whole_length
        } else {
            offset
        }
    }

    fn drawn_text(&self) -> String {
        let mut drawn = String::with_capacity(self.text.len());
        let mut copied = 0;
        for it in &self.redrawn {
            drawn.push_str(self.text.get(copied..it.source.start).unwrap_or_default());
            drawn.push_str(it.drawn_as);
            copied = it.source.end;
        }
        drawn.push_str(self.text.get(copied..).unwrap_or_default());
        if self.is_cut() {
            drawn.push_str(CUT_MARK);
        }
        drawn
    }
}

fn redrawn_characters(text: &str) -> Vec<Redrawn> {
    let mut redrawn: Vec<Redrawn> = Vec::new();
    let mut column = 0;
    for (offset, character) in text.char_indices() {
        let drawn_as = match character {
            '\t' => TAB_SPACES.get(column % TAB_SPACES.len()..),
            _ => break_picture(character),
        };
        let Some(drawn_as) = drawn_as else {
            column += 1;
            continue;
        };
        let drawn_start = match redrawn.last() {
            Some(last) => last.drawn_end() + offset - last.source.end,
            None => offset,
        };
        redrawn.push(Redrawn {
            source: offset..offset + character.len_utf8(),
            drawn_start,
            drawn_as,
        });
        column += drawn_as.chars().count();
    }
    redrawn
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
        let sides: Vec<(RunSide, &str)> = lines
            .iter()
            .zip(&cut)
            .map(|(line, cut)| {
                let side = match line.kind {
                    LineKind::Removed => RunSide::Removed,
                    LineKind::Added => RunSide::Added,
                    LineKind::Context => RunSide::Other,
                };
                (side, cut.text)
            })
            .collect();
        let parts = changed_parts_by_line(&sides);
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
            added: unified
                .iter()
                .filter(|row| row.kind == RowKind::Added)
                .count(),
            removed: unified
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
    pub(crate) fn coloured(
        mut self,
        lines: &[DiffLine],
        is_for_split: bool,
        highlight: &mut SideHighlighter<'_>,
    ) -> FileRows {
        let is_for_split = is_for_split && self.offers_split();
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
