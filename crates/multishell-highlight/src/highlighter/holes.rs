use std::ops::Range;

use crate::Span;
use crate::ranges::subtract;

pub(super) struct Hole {
    pub(super) pattern: usize,
    pub(super) range: Range<usize>,
}

/// The code inside a string's interpolation, captured `@embedded` or `@none`, cut out of the
/// spans around it: as a plain span it erased the code's own colours.
pub(super) struct Holes(Vec<Hole>);

impl Holes {
    pub(super) fn new(mut holes: Vec<Hole>) -> Self {
        holes.sort_by_key(|hole| hole.range.start);
        Self(holes)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `span` less each hole inside it, as a span around the hole would have been under the
    /// mark; one on the hole's own range keeps it only from a later pattern.
    pub(super) fn cut(&self, span: Span, pattern: usize) -> Vec<Span> {
        let mut inside: Vec<Range<usize>> = Vec::new();
        let first = self
            .0
            .partition_point(|hole| hole.range.start < span.range.start);
        for hole in self
            .0
            .iter()
            .skip(first)
            .take_while(|hole| hole.range.start < span.range.end)
        {
            let is_covered = hole.range.end <= span.range.end
                && (hole.range != span.range || hole.pattern > pattern);
            // A hole nested in one already cut is gone with it.
            let is_nested = inside
                .last()
                .is_some_and(|last| hole.range.start < last.end);
            if is_covered && !is_nested {
                inside.push(hole.range.clone());
            }
        }
        if inside.is_empty() {
            return vec![span];
        }
        subtract(&span.range, &inside)
            .into_iter()
            .map(|range| Span::new(range, span.role))
            .collect()
    }
}
