//! How smooth a second was, judged by its longest frame, which reads the same
//! on a 60 Hz display as on a 120 Hz one where a frame count would not.

use std::time::Duration;

/// Two frames missed at 60 Hz: a hitch someone notices.
const HITCH_THRESHOLD: Duration = Duration::from_millis(50);
/// Reads as the app hanging.
pub(super) const STALL_THRESHOLD: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Smoothness {
    Smooth,
    Hitched,
    Stalled,
}

impl Smoothness {
    pub(super) fn of(longest_frame: Option<Duration>) -> Smoothness {
        match longest_frame {
            Some(frame) if frame >= STALL_THRESHOLD => Smoothness::Stalled,
            Some(frame) if frame >= HITCH_THRESHOLD => Smoothness::Hitched,
            _ => Smoothness::Smooth,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_is_judged_by_its_longest_frame() {
        let judged = |milliseconds| Smoothness::of(Some(Duration::from_millis(milliseconds)));
        assert_eq!(judged(49), Smoothness::Smooth);
        assert_eq!(judged(50), Smoothness::Hitched);
        assert_eq!(judged(99), Smoothness::Hitched);
        assert_eq!(judged(100), Smoothness::Stalled);
        assert_eq!(Smoothness::of(None), Smoothness::Smooth);
    }
}
