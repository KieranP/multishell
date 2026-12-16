//! The Search page's rows from what git found: a row per file, its lines
//! under it, and what Up and Down step to. See Docs/design/files/project-search.md.

use std::collections::HashSet;
use std::ops::Range;

use multishell_daemon::{TextSearchFileHits, TextSearchHit, TextSearchResults};

use crate::files::LineMatch;
use crate::words::t;

/// How far into a line its first match may sit before the start is cut, and
/// how much is kept before it then, in UTF-16 units as the Swift app counted.
const MATCH_REACH: usize = 16;
const LEAD_BEFORE_MATCH: usize = 10;
const ELLIPSIS: &str = "…";

/// A line of a file, which Return opens.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct HitId {
    pub(crate) path: String,
    pub(crate) line: usize,
}

/// A piece of a line as drawn, a match lit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HitRun {
    pub(crate) text: String,
    pub(crate) is_match: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SearchRow {
    File {
        path: String,
        name: String,
        /// With its trailing slash; `None` at the worktree's top.
        folder: Option<String>,
        match_count: usize,
        is_collapsed: bool,
    },
    Hit {
        id: HitId,
        runs: Vec<HitRun>,
        is_selected: bool,
    },
}

impl SearchRow {
    /// A line is drawn shorter than its file's row.
    pub(crate) fn is_hit(&self) -> bool {
        matches!(self, SearchRow::Hit { .. })
    }
}

/// Where a list's rows moved between two builds, as the old rows replaced and
/// how many new ones stand in for them; `None` where nothing moved.
pub(crate) fn changed_span<T: PartialEq>(old: &[T], new: &[T]) -> Option<(Range<usize>, usize)> {
    let kept_before = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    if kept_before == old.len() && kept_before == new.len() {
        return None;
    }
    let kept_after = old[kept_before..]
        .iter()
        .rev()
        .zip(new[kept_before..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    Some((
        kept_before..old.len() - kept_after,
        new.len() - kept_before - kept_after,
    ))
}

/// The file rows, each followed by its lines unless collapsed.
pub(crate) fn search_rows(
    results: &TextSearchResults,
    collapsed: &HashSet<String>,
    selected: Option<&HitId>,
) -> Vec<SearchRow> {
    let mut rows = Vec::new();
    for file in &results.files {
        let (folder, name) = split_path(&file.path);
        let is_collapsed = collapsed.contains(&file.path);
        rows.push(SearchRow::File {
            path: file.path.clone(),
            name,
            folder,
            match_count: file.match_count(),
            is_collapsed,
        });
        if is_collapsed {
            continue;
        }
        for hit in &file.hits {
            let id = HitId {
                path: file.path.clone(),
                line: hit.line,
            };
            rows.push(SearchRow::Hit {
                is_selected: selected == Some(&id),
                runs: hit_runs(hit),
                id,
            });
        }
    }
    rows
}

/// Split at the last slash, the folder keeping it.
pub(crate) fn split_path(path: &str) -> (Option<String>, String) {
    match path.rfind('/') {
        Some(slash) => (
            Some(path[..=slash].to_owned()),
            path[slash + 1..].to_owned(),
        ),
        None => (None, path.to_owned()),
    }
}

fn utf16_units(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// The byte where `units` UTF-16 units in falls, moved on to a character's start.
fn byte_at_units(text: &str, units: usize) -> usize {
    let mut counted = 0;
    for (byte, character) in text.char_indices() {
        if counted >= units {
            return byte;
        }
        counted += character.len_utf16();
    }
    text.len()
}

/// The line as drawn: its indent dropped, its start cut where the first
/// match sits far in, each match lit, `…` where it was cut.
pub(crate) fn hit_runs(hit: &TextSearchHit) -> Vec<HitRun> {
    let text = hit.text.as_str();
    let indent = text.len() - text.trim_start_matches([' ', '\t']).len();
    let first_match = hit.matches.first().map_or(indent, |it| it.start);
    let mut start = indent.min(first_match);
    let reach = utf16_units(&text[start..first_match]);
    if reach > MATCH_REACH {
        let wanted = utf16_units(&text[..first_match]) - LEAD_BEFORE_MATCH;
        start = byte_at_units(text, wanted);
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
        push(&text[offset..found.start], false);
        push(&text[found.clone()], true);
        offset = found.end;
    }
    push(&text[offset..], false);
    if hit.is_cut_at_end {
        push(ELLIPSIS, false);
    }
    runs
}

/// What `hit`'s line matched first, as its file tab finds it again.
pub(crate) fn first_match(results: &TextSearchResults, hit: &HitId) -> Option<LineMatch> {
    let file = results.files.iter().find(|file| file.path == hit.path)?;
    let line = file.hits.iter().find(|it| it.line == hit.line)?;
    let range = line.matches.first()?;
    Some(LineMatch {
        text: line.text.get(range.clone())?.to_owned(),
        column: line.text_offset + range.start,
    })
}

/// The widest line number listed, which sets the numbers' column.
pub(crate) fn widest_line_number(files: &[TextSearchFileHits]) -> usize {
    files
        .iter()
        .filter_map(|file| file.hits.last().map(|hit| hit.line))
        .max()
        .unwrap_or(0)
}

/// `37 matches in 6 files`, `First …` where git was stopped; `None` with
/// no file listed.
pub(crate) fn search_summary(results: &TextSearchResults) -> Option<String> {
    if results.files.is_empty() {
        return None;
    }
    let summary = t!(
        "search-page-summary",
        matches = t!("search-page-match-count", count = results.match_count),
        files = t!("search-page-file-count", count = results.files.len())
    );
    Some(match results.is_capped {
        true => t!("search-page-capped", summary = summary),
        false => summary,
    })
}

/// What the page says in place of its rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SearchPlaceholder {
    /// No query: what the search covers.
    Prompt,
    Searching,
    NoMatches,
}

/// `None` where rows or git's refusal show instead.
pub(crate) fn search_placeholder(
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
pub(crate) fn stepped_hit(
    lines: &[(HitId, bool)],
    selected: Option<&HitId>,
    is_down: bool,
) -> Option<HitId> {
    let Some(at) = selected.and_then(|it| lines.iter().position(|(id, _)| id == it)) else {
        return match is_down {
            true => first_shown(lines.iter()),
            false => first_shown(lines.iter().rev()),
        };
    };
    match is_down {
        true => {
            first_shown(lines[at + 1..].iter()).or_else(|| first_shown(lines[..=at].iter().rev()))
        }
        false => first_shown(lines[..at].iter().rev()).or_else(|| first_shown(lines[at..].iter())),
    }
}

fn first_shown<'a>(mut lines: impl Iterator<Item = &'a (HitId, bool)>) -> Option<HitId> {
    lines
        .find(|(_, is_shown)| *is_shown)
        .map(|(id, _)| id.clone())
}

#[cfg(test)]
mod tests;
