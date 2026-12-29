//! The Search page's rows from what git found: a row per file, its lines
//! under it, and what Up and Down step to. See docs/design/files/project-search.md.

use std::collections::HashSet;
use std::ops::Range;

use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_core::shared::text::{byte_at_utf16, utf16_length};
use multishell_git::{TextSearchFileHits, TextSearchHit, TextSearchResults};

use crate::files::{LineMatch, split_path};
use crate::words::t;

/// How far into a line its first match may sit before the start is cut, and
/// how much is kept before it then, in UTF-16 units.
const MATCH_REACH: usize = 16;
const LEAD_BEFORE_MATCH: usize = 10;
const ELLIPSIS: &str = "…";

/// A line of a file, which Return opens.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct HitId {
    pub(super) path: String,
    pub(super) line: usize,
}

/// A piece of a line as drawn, a match lit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct HitRun {
    pub(super) text: String,
    pub(super) is_match: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SearchRow {
    File(SearchedFile),
    Hit(HitLine),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SearchedFile {
    pub(super) path: String,
    pub(super) name: String,
    /// With its trailing slash; `None` at the worktree's top.
    pub(super) folder: Option<String>,
    pub(super) match_count: usize,
    pub(super) is_collapsed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct HitLine {
    pub(super) id: HitId,
    pub(super) runs: Vec<HitRun>,
    pub(super) is_selected: bool,
}

impl SearchRow {
    /// A line is drawn shorter than its file's row.
    pub(super) fn is_hit(&self) -> bool {
        matches!(self, SearchRow::Hit(_))
    }

    pub(super) fn is_selected(&self) -> bool {
        matches!(self, SearchRow::Hit(hit) if hit.is_selected)
    }
}

/// Where a list's rows moved between two builds, as the old rows replaced and
/// how many new ones stand in for them; `None` where nothing moved.
pub(super) fn changed_span<T: PartialEq>(old: &[T], new: &[T]) -> Option<(Range<usize>, usize)> {
    let kept_before = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    if kept_before == old.len() && kept_before == new.len() {
        return None;
    }
    let (_, old_rest) = old.split_at(kept_before);
    let (_, new_rest) = new.split_at(kept_before);
    let kept_after = old_rest
        .iter()
        .rev()
        .zip(new_rest.iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    Some((
        kept_before..old.len() - kept_after,
        new.len() - kept_before - kept_after,
    ))
}

/// The file rows, each followed by its lines unless collapsed.
pub(super) fn search_rows(
    results: &TextSearchResults,
    collapsed: &HashSet<String>,
    selected: Option<&HitId>,
) -> Vec<SearchRow> {
    let mut rows = Vec::new();
    for file in &results.files {
        let (folder, name) = split_path(&file.path);
        let is_collapsed = collapsed.contains(&file.path);
        rows.push(SearchRow::File(SearchedFile {
            path: file.path.clone(),
            name,
            folder,
            match_count: file.match_count(),
            is_collapsed,
        }));
        if is_collapsed {
            continue;
        }
        for hit in &file.hits {
            let id = HitId {
                path: file.path.clone(),
                line: hit.line,
            };
            rows.push(SearchRow::Hit(HitLine {
                is_selected: selected == Some(&id),
                runs: hit_runs(hit),
                id,
            }));
        }
    }
    rows
}

/// The line as drawn: its indent dropped, its start cut where the first
/// match sits far in, each match lit, `…` where it was cut.
fn hit_runs(hit: &TextSearchHit) -> Vec<HitRun> {
    let text = hit.text.as_str();
    let indent = text.len() - text.trim_start_matches([' ', '\t']).len();
    let first_match = hit.matches.first().map_or(indent, |it| it.start);
    let mut start = indent.min(first_match);
    let text_in = |range: Range<usize>| text.get(range).unwrap_or_default();
    let reach = utf16_length(text_in(start..first_match));
    if reach > MATCH_REACH {
        let wanted = utf16_length(text_in(0..first_match)) - LEAD_BEFORE_MATCH;
        start = byte_at_utf16(text, wanted);
    }
    let mut runs = Vec::new();
    let mut push = |piece: &str, is_match: bool| {
        if !piece.is_empty() {
            runs.push(HitRun {
                text: piece.to_owned(),
                is_match,
            });
        }
    };
    if hit.is_cut_at_start || start > indent {
        push(ELLIPSIS, false);
    }
    let mut offset = start;
    for found in &hit.matches {
        if found.start < offset {
            continue;
        }
        push(text_in(offset..found.start), false);
        push(text_in(found.clone()), true);
        offset = found.end;
    }
    push(text_in(offset..text.len()), false);
    if hit.is_cut_at_end {
        push(ELLIPSIS, false);
    }
    runs
}

/// What `hit`'s line matched first, as its file tab finds it again.
pub(super) fn first_match(results: &TextSearchResults, hit: &HitId) -> Option<LineMatch> {
    let file = results.files.iter().find(|file| file.path == hit.path)?;
    let line = file.hits.iter().find(|it| it.line == hit.line)?;
    let range = line.matches.first()?;
    Some(LineMatch {
        text: line.text.get(range.clone())?.to_owned(),
        column: line.text_offset + range.start,
    })
}

/// The widest line number listed, which sets the numbers' column.
pub(super) fn widest_line_number(files: &[TextSearchFileHits]) -> usize {
    files
        .iter()
        .filter_map(|file| file.hits.last().map(|hit| hit.line))
        .max()
        .unwrap_or(0)
}

/// `37 matches in 6 files`, `First …` where git was stopped; `None` with
/// no file listed.
pub(super) fn search_summary(results: &TextSearchResults) -> Option<String> {
    if results.files.is_empty() {
        return None;
    }
    let summary = t!(
        "search-page-summary",
        matches = t!("match-count", count = results.match_count),
        files = t!("search-page-file-count", count = results.files.len())
    );
    Some(match results.is_capped {
        true => t!("search-page-capped", summary = summary),
        false => summary,
    })
}

/// What the page says in place of its rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SearchPlaceholder {
    /// No query: what the search covers.
    Prompt,
    Searching,
    NoMatches,
}

/// `None` where rows or git's refusal show instead.
pub(super) fn search_placeholder(
    is_query_empty: bool,
    shows_failure: bool,
    lists_files: bool,
    is_searching_new_query: bool,
) -> Option<SearchPlaceholder> {
    if is_query_empty {
        return Some(SearchPlaceholder::Prompt);
    }
    if shows_failure || lists_files {
        return None;
    }
    Some(match is_searching_new_query {
        true => SearchPlaceholder::Searching,
        false => SearchPlaceholder::NoMatches,
    })
}

/// The line Up or Down selects among `lines`, each with whether its file shows
/// it: the next shown that way, else the nearest back; with none, an end.
pub(super) fn stepped_hit(
    lines: &[(HitId, bool)],
    selected: Option<&HitId>,
    direction: CycleDirection,
) -> Option<HitId> {
    let Some(at) = selected.and_then(|it| lines.iter().position(|(id, _)| id == it)) else {
        return match direction {
            CycleDirection::Next => first_shown(lines.iter()),
            CycleDirection::Previous => first_shown(lines.iter().rev()),
        };
    };
    match direction {
        CycleDirection::Next => {
            let (through_it, after) = lines.split_at(at + 1);
            first_shown(after.iter()).or_else(|| first_shown(through_it.iter().rev()))
        }
        CycleDirection::Previous => {
            let (before, from_it) = lines.split_at(at);
            first_shown(before.iter().rev()).or_else(|| first_shown(from_it.iter()))
        }
    }
}

fn first_shown<'a>(mut lines: impl Iterator<Item = &'a (HitId, bool)>) -> Option<HitId> {
    lines
        .find(|(_, is_shown)| *is_shown)
        .map(|(id, _)| id.clone())
}

#[cfg(test)]
mod tests;
