//! The run of ports each worktree's servers take, numbered from the starting
//! port; see docs/design/worktrees/ports.md.

use std::ops::RangeInclusive;

pub const HIGHEST_PORT: i64 = 65_535;
/// Below it are the well-known ports, which system services claim.
const LOWEST_START: i64 = 1024;
pub const STARTS: RangeInclusive<i64> = LOWEST_START..=HIGHEST_PORT;
/// Up to one block taking every port from the lowest start.
pub const SIZES: RangeInclusive<i64> = 1..=(HIGHEST_PORT - LOWEST_START + 1);
/// Every block some start and size could fit, the last at size one.
pub(crate) const INDICES: RangeInclusive<i64> = 0..=(HIGHEST_PORT - LOWEST_START);
pub(crate) const DEFAULT_START: i64 = 3000;
pub(crate) const DEFAULT_SIZE: i64 = 10;

/// The first port of a block, `None` where it would end past `HIGHEST_PORT`.
pub(crate) fn first_port(index: i64, start: i64, size: i64) -> Option<u16> {
    if !INDICES.contains(&index) {
        return None;
    }
    let first = start + index * size;
    if first + size - 1 > HIGHEST_PORT {
        return None;
    }
    u16::try_from(first).ok()
}

pub(crate) fn clamped(value: i64, range: &RangeInclusive<i64>) -> i64 {
    value.clamp(*range.start(), *range.end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_has_a_first_port_only_where_it_ends_by_the_highest_port() {
        assert_eq!(first_port(0, 3000, 10), Some(3000));
        assert_eq!(first_port(2, 3000, 10), Some(3020));
        assert_eq!(first_port(0, 65_535, 1), Some(65_535));
        assert_eq!(first_port(0, 65_530, 10), None);
        assert_eq!(first_port(-1, 3000, 10), None);
        assert_eq!(first_port(64_512, 1024, 1), None);
    }
}
