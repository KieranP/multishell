//! The highest-scoring paths offered, kept as they go by rather than all
//! sorted, since one letter names nearly every path of a large repository.

use std::cmp::Ordering;

pub(super) struct BestPaths {
    limit: usize,
    /// Best first, each path once.
    kept: Vec<(i32, String)>,
}

impl BestPaths {
    pub(super) fn new(limit: usize) -> BestPaths {
        BestPaths {
            limit,
            kept: Vec::new(),
        }
    }

    pub(super) fn into_paths(self) -> Vec<String> {
        self.kept.into_iter().map(|(_, path)| path).collect()
    }

    /// Whether `offer` would keep it: one comparison against the last kept.
    pub(super) fn would_keep(&self, path: &str, score: i32) -> bool {
        match self.kept.last() {
            Some(last) if self.kept.len() >= self.limit => {
                ranking(score, path, last.0, &last.1) == Ordering::Less
            }
            _ => self.limit > 0,
        }
    }

    pub(super) fn offer(&mut self, path: &str, score: i32) {
        if !self.would_keep(path, score) {
            return;
        }
        let index = self.kept.partition_point(|(kept_score, kept)| {
            ranking(*kept_score, kept, score, path) == Ordering::Less
        });
        if self
            .kept
            .get(index)
            .is_some_and(|(kept_score, kept)| *kept_score == score && kept == path)
        {
            return;
        }
        self.kept.insert(index, (score, path.to_owned()));
        self.kept.truncate(self.limit);
    }
}

/// Best score first; a tie goes to the shorter path, the more general one,
/// then to path order.
fn ranking(score: i32, path: &str, other_score: i32, other: &str) -> Ordering {
    other_score
        .cmp(&score)
        .then_with(|| path.len().cmp(&other.len()))
        .then_with(|| path.cmp(other))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_highest_scores_best_first_up_to_the_limit() {
        let mut best = BestPaths::new(2);
        for (path, score) in [("a", 1), ("b", 5), ("c", 3), ("d", 4)] {
            best.offer(path, score);
        }
        assert_eq!(best.into_paths(), ["b", "d"]);
    }

    #[test]
    fn equal_scores_keep_path_order_whichever_arrives_first() {
        let mut best = BestPaths::new(2);
        for path in ["c", "a", "b"] {
            best.offer(path, 1);
        }
        assert_eq!(best.into_paths(), ["a", "b"]);
    }

    #[test]
    fn a_path_offered_twice_is_kept_once() {
        let mut best = BestPaths::new(3);
        for path in ["a", "b", "a"] {
            best.offer(path, 0);
        }
        assert_eq!(best.into_paths(), ["a", "b"]);
    }
}
