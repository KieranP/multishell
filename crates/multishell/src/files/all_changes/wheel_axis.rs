//! One wheel gesture's axis in the All changes tab, kept from its first moving
//! event through its momentum; see Docs/design/files/all-changes-tab.md.

use std::time::{Duration, Instant};

use gpui::TouchPhase;

/// Linux reports no gesture's start, so a pause this long starts a new one.
const GESTURE_PAUSE: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum WheelAxis {
    Vertical,
    Sideways,
}

#[derive(Default)]
pub(crate) struct WheelAxisLock {
    locked: Option<WheelAxis>,
    last_event: Option<Instant>,
}

impl WheelAxisLock {
    /// The axis an event moves. A trackpad's gesture keeps the axis its first
    /// moving event leaned to; a mouse wheel's notches each lean their own way.
    pub(crate) fn axis(
        &mut self,
        sideways: f32,
        down: f32,
        phase: TouchPhase,
        is_precise: bool,
        at: Instant,
    ) -> WheelAxis {
        let leans = if down.abs() >= sideways.abs() {
            WheelAxis::Vertical
        } else {
            WheelAxis::Sideways
        };
        if !is_precise {
            return leans;
        }
        let is_after_pause = self
            .last_event
            .is_none_or(|last| at.saturating_duration_since(last) > GESTURE_PAUSE);
        self.last_event = Some(at);
        if phase == TouchPhase::Started || is_after_pause {
            self.locked = None;
        }
        if self.locked.is_none() && (sideways != 0.0 || down != 0.0) {
            self.locked = Some(leans);
        }
        self.locked.unwrap_or(WheelAxis::Vertical)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames(start: Instant) -> impl Iterator<Item = Instant> {
        (0..).map(move |frame| start + Duration::from_millis(16 * frame))
    }

    #[test]
    fn a_sideways_swipe_leaning_vertical_for_a_frame_stays_sideways() {
        let mut lock = WheelAxisLock::default();
        let mut at = frames(Instant::now());

        let first = lock.axis(0.0, 0.0, TouchPhase::Started, true, at.next().unwrap());
        let moving = lock.axis(-12.0, 1.0, TouchPhase::Moved, true, at.next().unwrap());
        let leaning = lock.axis(-1.0, 4.0, TouchPhase::Moved, true, at.next().unwrap());

        assert_eq!(first, WheelAxis::Vertical);
        assert_eq!(moving, WheelAxis::Sideways);
        assert_eq!(leaning, WheelAxis::Sideways);
    }

    #[test]
    fn momentum_after_the_fingers_lift_keeps_the_gestures_axis() {
        let mut lock = WheelAxisLock::default();
        let mut at = frames(Instant::now());
        lock.axis(-12.0, 0.0, TouchPhase::Moved, true, at.next().unwrap());
        lock.axis(0.0, 0.0, TouchPhase::Ended, true, at.next().unwrap());

        let momentum = lock.axis(-1.0, 3.0, TouchPhase::Moved, true, at.next().unwrap());

        assert_eq!(momentum, WheelAxis::Sideways);
    }

    #[test]
    fn a_new_gesture_chooses_its_axis_again() {
        let mut lock = WheelAxisLock::default();
        let mut at = frames(Instant::now());
        lock.axis(-12.0, 0.0, TouchPhase::Moved, true, at.next().unwrap());

        lock.axis(0.0, 0.0, TouchPhase::Started, true, at.next().unwrap());
        let next = lock.axis(0.0, 9.0, TouchPhase::Moved, true, at.next().unwrap());

        assert_eq!(next, WheelAxis::Vertical);
    }

    #[test]
    fn a_pause_starts_a_new_gesture_where_the_system_reports_no_start() {
        let start = Instant::now();
        let mut lock = WheelAxisLock::default();
        lock.axis(-12.0, 0.0, TouchPhase::Moved, true, start);

        let later = lock.axis(0.0, 9.0, TouchPhase::Moved, true, start + GESTURE_PAUSE * 2);

        assert_eq!(later, WheelAxis::Vertical);
    }

    #[test]
    fn each_mouse_wheel_notch_moves_the_way_it_leans() {
        let mut lock = WheelAxisLock::default();
        let mut at = frames(Instant::now());

        let down = lock.axis(0.0, 3.0, TouchPhase::Moved, false, at.next().unwrap());
        let sideways = lock.axis(3.0, 0.0, TouchPhase::Moved, false, at.next().unwrap());

        assert_eq!(down, WheelAxis::Vertical);
        assert_eq!(sideways, WheelAxis::Sideways);
    }
}
