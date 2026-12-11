//! Which owed file reads the All changes tab starts next.

use std::collections::VecDeque;

/// Up to `room` paths near the screen, taken from `queue` in its order. A path
/// away from the screen stays queued until the list nears it, and one whose
/// read is still out stays queued, the file having changed since that read began.
pub(crate) fn next_reads(
    queue: &mut VecDeque<String>,
    is_near: impl Fn(&str) -> bool,
    is_in_flight: impl Fn(&str) -> bool,
    room: usize,
) -> Vec<String> {
    let mut taken = Vec::new();
    let mut waiting = VecDeque::new();
    while taken.len() < room {
        let Some(path) = queue.pop_front() else {
            break;
        };
        if is_near(&path) && !is_in_flight(&path) {
            taken.push(path);
        } else {
            waiting.push_back(path);
        }
    }
    waiting.append(queue);
    *queue = waiting;
    taken
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue(paths: &[&str]) -> VecDeque<String> {
        paths.iter().map(|path| (*path).to_owned()).collect()
    }

    #[test]
    fn reads_start_in_queue_order_up_to_the_room_left() {
        let mut owed = queue(&["a", "b", "c"]);

        let taken = next_reads(&mut owed, |_| true, |_| false, 2);

        assert_eq!(taken, ["a", "b"]);
        assert_eq!(owed, queue(&["c"]));
    }

    #[test]
    fn a_file_changed_while_its_read_is_out_stays_owed_a_read_after_it() {
        let mut owed = queue(&["a", "b"]);

        let taken = next_reads(&mut owed, |_| true, |path| path == "a", 4);

        assert_eq!(taken, ["b"]);
        assert_eq!(owed, queue(&["a"]));
    }

    #[test]
    fn files_away_from_the_screen_stay_owed_in_order_while_near_ones_are_read() {
        let mut owed = queue(&["far", "near", "farther", "nearer"]);

        let taken = next_reads(&mut owed, |path| path.starts_with("near"), |_| false, 4);

        assert_eq!(taken, ["near", "nearer"]);
        assert_eq!(owed, queue(&["far", "farther"]));
    }
}
