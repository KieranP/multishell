//! The All changes tab's owed file reads, in the order they were owed.

use std::collections::{HashSet, VecDeque};

/// Each path at most once. A set beside the order keeps a re-list of
/// thousands of files from scanning the queue once a file.
#[derive(Default)]
pub(crate) struct ReadQueue {
    order: VecDeque<String>,
    queued: HashSet<String>,
}

impl ReadQueue {
    /// Owes `path` a read, after those already owed; a path owed already keeps its place.
    pub(crate) fn push(&mut self, path: &str) {
        if !self.queued.contains(path) {
            self.queued.insert(path.to_owned());
            self.order.push_back(path.to_owned());
        }
    }

    pub(crate) fn holds(&self, path: &str) -> bool {
        self.queued.contains(path)
    }

    pub(crate) fn retain(&mut self, keep: impl Fn(&str) -> bool) {
        self.order.retain(|path| keep(path));
        self.queued.retain(|path| keep(path));
    }

    pub(crate) fn clear(&mut self) {
        self.order.clear();
        self.queued.clear();
    }

    /// Up to `room` paths near the screen, taken in queue order. A path away
    /// from the screen stays queued until the list nears it, and one whose read
    /// is still out stays queued, the file having changed since that read began.
    pub(crate) fn next_reads(
        &mut self,
        is_near: impl Fn(&str) -> bool,
        is_in_flight: impl Fn(&str) -> bool,
        room: usize,
    ) -> Vec<String> {
        let mut taken = Vec::new();
        let mut waiting = VecDeque::new();
        while taken.len() < room {
            let Some(path) = self.order.pop_front() else {
                break;
            };
            if is_near(&path) && !is_in_flight(&path) {
                self.queued.remove(&path);
                taken.push(path);
            } else {
                waiting.push_back(path);
            }
        }
        waiting.append(&mut self.order);
        self.order = waiting;
        taken
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue(paths: &[&str]) -> ReadQueue {
        let mut queue = ReadQueue::default();
        for path in paths {
            queue.push(path);
        }
        queue
    }

    fn owed(queue: &mut ReadQueue) -> Vec<String> {
        queue.next_reads(|_| true, |_| false, usize::MAX)
    }

    #[test]
    fn reads_start_in_queue_order_up_to_the_room_left() {
        let mut queue = queue(&["a", "b", "c"]);

        let taken = queue.next_reads(|_| true, |_| false, 2);

        assert_eq!(taken, ["a", "b"]);
        assert_eq!(owed(&mut queue), ["c"]);
    }

    #[test]
    fn a_file_changed_while_its_read_is_out_stays_owed_a_read_after_it() {
        let mut queue = queue(&["a", "b"]);

        let taken = queue.next_reads(|_| true, |path| path == "a", 4);

        assert_eq!(taken, ["b"]);
        assert_eq!(owed(&mut queue), ["a"]);
    }

    #[test]
    fn files_away_from_the_screen_stay_owed_in_order_while_near_ones_are_read() {
        let mut queue = queue(&["far", "near", "farther", "nearer"]);

        let taken = queue.next_reads(|path| path.starts_with("near"), |_| false, 4);

        assert_eq!(taken, ["near", "nearer"]);
        assert_eq!(owed(&mut queue), ["far", "farther"]);
    }

    #[test]
    fn a_file_owed_twice_is_read_once_at_its_first_place() {
        let mut queue = queue(&["a", "b", "a"]);

        assert_eq!(owed(&mut queue), ["a", "b"]);
    }

    #[test]
    fn a_file_read_is_owed_again_when_it_changes_after() {
        let mut queue = queue(&["a"]);
        owed(&mut queue);

        queue.push("a");

        assert_eq!(owed(&mut queue), ["a"]);
    }

    #[test]
    fn a_file_left_out_of_the_list_is_no_longer_owed_and_can_be_owed_again() {
        let mut queue = queue(&["a", "b"]);

        queue.retain(|path| path == "b");
        queue.push("a");

        assert_eq!(owed(&mut queue), ["b", "a"]);
    }
}
