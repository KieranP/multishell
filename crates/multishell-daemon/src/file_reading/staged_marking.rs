//! Marks a file's changes that the index holds as well as the disk.

use std::collections::{HashMap, HashSet};

use multishell_git::committed_side::CommittedSide;

use super::patch::{self, DiffLine, LineKind, ParsedPatch};
use super::text_decoding::TextEncoding;

/// The rows, those the index holds marked staged where the side marks staging.
pub(super) fn marked_from_patch(
    lines: Vec<DiffLine>,
    staged: Option<&[u8]>,
    encoding: TextEncoding,
    side: &CommittedSide,
) -> Vec<DiffLine> {
    let staged_lines = match (side.marks_staging, staged) {
        (true, Some(staged)) => match patch::parse(staged, encoding) {
            ParsedPatch::Lines(staged) => staged,
            _ => return lines,
        },
        _ => return lines,
    };
    marking_staged(lines, &staged_lines)
}

/// Where an addition sits: the committed line it comes before, and its text.
#[derive(PartialEq, Eq, Hash)]
struct Addition {
    before_old_line: u32,
    text: String,
}

/// Follows a diff's lines in order. Both diffs are walked by it, as an addition
/// in one is looked up by where it sits in the other.
struct AdditionWalk {
    next_old_line: u32,
}

impl AdditionWalk {
    fn new() -> AdditionWalk {
        AdditionWalk { next_old_line: 1 }
    }

    /// Steps over `line`, which is an addition where this is not `None`.
    fn addition_at(&mut self, line: &DiffLine) -> Option<Addition> {
        if line.kind == LineKind::Added {
            return Some(Addition {
                before_old_line: self.next_old_line,
                text: line.text.clone(),
            });
        }
        self.next_old_line = line.old_number.unwrap_or(self.next_old_line) + 1;
        None
    }
}

/// Marks the changes on disk the index holds too, matched across the two diffs
/// against `HEAD`, which one algorithm made so an edit splits alike in both.
fn marking_staged(working: Vec<DiffLine>, staged: &[DiffLine]) -> Vec<DiffLine> {
    let staged_removals: HashSet<u32> = staged
        .iter()
        .filter(|line| line.kind == LineKind::Removed)
        .filter_map(|line| line.old_number)
        .collect();
    let mut staged_additions: HashMap<Addition, usize> = HashMap::new();
    let mut staged_walk = AdditionWalk::new();
    for addition in staged
        .iter()
        .filter_map(|line| staged_walk.addition_at(line))
    {
        *staged_additions.entry(addition).or_default() += 1;
    }
    let mut working_walk = AdditionWalk::new();
    working
        .into_iter()
        .map(|mut line| {
            if let Some(addition) = working_walk.addition_at(&line) {
                if let Some(count) = staged_additions.get_mut(&addition)
                    && *count > 0
                {
                    *count -= 1;
                    line.is_staged = true;
                }
            } else if line.kind == LineKind::Removed {
                line.is_staged = line
                    .old_number
                    .is_some_and(|number| staged_removals.contains(&number));
            }
            line
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::LineKind::*;
    use super::*;

    #[test]
    fn a_change_the_index_holds_is_staged_and_one_made_since_is_not() {
        let working = vec![
            DiffLine::new(Removed, Some(1), None, "a"),
            DiffLine::new(Added, None, Some(1), "A"),
            DiffLine::new(Context, Some(2), Some(2), "b"),
            DiffLine::new(Removed, Some(3), None, "c"),
            DiffLine::new(Added, None, Some(3), "new"),
        ];
        let staged = [
            DiffLine::new(Removed, Some(1), None, "a"),
            DiffLine::new(Added, None, Some(1), "A"),
            DiffLine::new(Context, Some(2), Some(2), "b"),
            DiffLine::new(Context, Some(3), Some(3), "c"),
        ];

        let marked: Vec<bool> = marking_staged(working, &staged)
            .iter()
            .map(|it| it.is_staged)
            .collect();

        assert_eq!(marked, [true, true, false, false, false]);
    }

    #[test]
    fn the_same_text_added_elsewhere_is_not_taken_for_the_staged_line() {
        let working = vec![
            DiffLine::new(Added, None, Some(1), "x"),
            DiffLine::new(Context, Some(1), Some(2), "keep"),
            DiffLine::new(Added, None, Some(3), "x"),
        ];
        let staged = [
            DiffLine::new(Context, Some(1), Some(1), "keep"),
            DiffLine::new(Added, None, Some(2), "x"),
        ];

        let marked: Vec<bool> = marking_staged(working, &staged)
            .iter()
            .map(|it| it.is_staged)
            .collect();

        assert_eq!(marked, [false, false, true]);
    }
}
