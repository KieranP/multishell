use std::ops::Range;

use crate::Role;

/// One highlighted range of a text, in bytes of its UTF-8.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    pub range: Range<usize>,
    pub role: Role,
}

impl Span {
    pub fn new(range: Range<usize>, role: Role) -> Self {
        Self { range, role }
    }

    /// Runs in text order that do not overlap, a later span winning as applied in turn, and a
    /// plain span clearing but leaving no run. Why each: docs/design/files/syntax-highlighting.md.
    pub(crate) fn runs(spans: &[Self], len: usize) -> Vec<Self> {
        let mut roles: Vec<Option<Role>> = vec![None; len];
        for span in spans {
            let end = span.range.end.min(len);
            let start = span.range.start.min(end);
            roles[start..end].fill(Some(span.role));
        }
        let mut runs = Vec::new();
        let mut start = 0;
        while start < len {
            let Some(role) = roles[start] else {
                start += 1;
                continue;
            };
            let end = roles[start..]
                .iter()
                .position(|other| *other != Some(role))
                .map_or(len, |offset| start + offset);
            if role != Role::Plain {
                runs.push(Self::new(start..end, role));
            }
            start = end;
        }
        runs
    }
}

#[cfg(test)]
mod tests {
    use super::Span;
    use crate::Role;

    #[test]
    fn overlapping_spans_become_runs_in_text_order_with_the_later_span_winning() {
        let spans = [
            Span::new(6..9, Role::String),
            Span::new(0..10, Role::Comment),
            Span::new(2..4, Role::Keyword),
            Span::new(8..14, Role::Number),
        ];

        assert_eq!(
            Span::runs(&spans, 12),
            [
                Span::new(0..2, Role::Comment),
                Span::new(2..4, Role::Keyword),
                Span::new(4..8, Role::Comment),
                Span::new(8..12, Role::Number),
            ]
        );
    }

    #[test]
    fn a_plain_span_clears_what_it_covers_and_leaves_no_run_of_its_own() {
        let spans = [
            Span::new(0..10, Role::String),
            Span::new(2..8, Role::Plain),
            Span::new(4..6, Role::Keyword),
        ];

        assert_eq!(
            Span::runs(&spans, 10),
            [
                Span::new(0..2, Role::String),
                Span::new(4..6, Role::Keyword),
                Span::new(8..10, Role::String),
            ]
        );
    }
}
