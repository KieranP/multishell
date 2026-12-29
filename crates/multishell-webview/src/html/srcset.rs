//! The images a `srcset` offers, split as the HTML standard has it.

use crate::replaced_ranges::with_replacements;

pub(super) struct Candidate<'srcset> {
    pub(super) address: &'srcset str,
    /// Its width or density, empty for neither.
    pub(super) descriptor: &'srcset str,
    address_start: usize,
}

/// An address runs to a space, so it may hold commas.
pub(super) fn candidates_of(srcset: &str) -> Vec<Candidate<'_>> {
    let mut candidates = Vec::new();
    let mut rest = srcset;
    loop {
        rest = rest.trim_start_matches(|it: char| it.is_ascii_whitespace() || it == ',');
        if rest.is_empty() {
            return candidates;
        }
        let address_start = srcset.len() - rest.len();
        let end = rest
            .find(|it: char| it.is_ascii_whitespace())
            .unwrap_or(rest.len());
        let (written, after) = rest.split_at(end);
        let address = written.trim_end_matches(',');
        let descriptor_end = if address.len() < written.len() {
            0
        } else {
            after.find(',').unwrap_or(after.len())
        };
        let (descriptor, next) = after.split_at(descriptor_end);
        candidates.push(Candidate {
            address,
            descriptor: descriptor.trim_ascii(),
            address_start,
        });
        rest = next;
    }
}

/// `srcset` with each address `renamed` has another for, and all else as written.
pub(super) fn with_addresses(srcset: &str, renamed: impl Fn(&str) -> Option<String>) -> String {
    let replacements = candidates_of(srcset).into_iter().filter_map(|candidate| {
        let start = candidate.address_start;
        let written = start..start + candidate.address.len();
        Some((written, renamed(candidate.address)?))
    });
    with_replacements(srcset, replacements)
}
