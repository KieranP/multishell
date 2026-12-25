//! Two times that may be missing, ordered for a list: one with none goes last, whichever
//! end the list starts from.

use std::cmp::Ordering;

pub(crate) fn newest_first<T: Ord>(a: Option<T>, b: Option<T>) -> Ordering {
    b.cmp(&a)
}

pub(crate) fn oldest_first<T: Ord>(a: Option<T>, b: Option<T>) -> Ordering {
    a.is_none().cmp(&b.is_none()).then_with(|| a.cmp(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(order: fn(Option<u8>, Option<u8>) -> Ordering) -> Vec<Option<u8>> {
        let mut times = vec![None, Some(2), Some(1), None, Some(3)];
        times.sort_by(|a, b| order(*a, *b));
        times
    }

    #[test]
    fn a_missing_time_goes_last_from_either_end() {
        assert_eq!(
            sorted(newest_first),
            [Some(3), Some(2), Some(1), None, None]
        );
        assert_eq!(
            sorted(oldest_first),
            [Some(1), Some(2), Some(3), None, None]
        );
    }
}
