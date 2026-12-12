//! Ghostty's cursor blink: lit and dark by turns while the pane has the
//! keyboard, lit again whenever output arrives or the keyboard comes back.

use std::time::{Duration, Instant};

/// Ghostty's `CURSOR_BLINK_INTERVAL`, each of the lit and dark halves.
pub(crate) const BLINK_INTERVAL: Duration = Duration::from_millis(600);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CursorBlink {
    lit_since: Instant,
}

impl CursorBlink {
    pub(crate) fn new(now: Instant) -> Self {
        Self { lit_since: now }
    }

    /// Ghostty's `reset_cursor_blink`: lit now, the next change a whole
    /// interval away.
    pub(crate) fn relight(&mut self, now: Instant) {
        self.lit_since = now;
    }

    pub(crate) fn is_lit(&self, now: Instant) -> bool {
        self.intervals_passed(now).is_multiple_of(2)
    }

    /// How long until the cursor goes dark or lights again.
    pub(crate) fn until_next_change(&self, now: Instant) -> Duration {
        let interval = BLINK_INTERVAL.as_nanos();
        let elapsed = now.saturating_duration_since(self.lit_since).as_nanos();
        let left = interval - elapsed % interval;
        Duration::from_nanos(u64::try_from(left).unwrap_or(u64::MAX))
    }

    fn intervals_passed(&self, now: Instant) -> u128 {
        now.saturating_duration_since(self.lit_since).as_nanos() / BLINK_INTERVAL.as_nanos()
    }
}

/// Ghostty's `renderer/cursor.zig` order: a pane without the keyboard
/// always shows its hollow cursor, and only a blinking one goes dark.
pub(crate) fn shows_cursor(is_focused: bool, blinks: bool, is_lit: bool) -> bool {
    !is_focused || !blinks || is_lit
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cursor_is_lit_for_an_interval_then_dark_for_the_next() {
        let start = Instant::now();
        let blink = CursorBlink::new(start);
        assert!(blink.is_lit(start));
        assert!(blink.is_lit(start + Duration::from_millis(599)));
        assert!(!blink.is_lit(start + Duration::from_millis(600)));
        assert!(blink.is_lit(start + Duration::from_millis(1200)));
    }

    #[test]
    fn output_lights_the_cursor_and_puts_the_next_change_an_interval_away() {
        let start = Instant::now();
        let mut blink = CursorBlink::new(start);
        let dark = start + Duration::from_millis(700);
        assert!(!blink.is_lit(dark));
        blink.relight(dark);
        assert!(blink.is_lit(dark));
        assert_eq!(blink.until_next_change(dark), BLINK_INTERVAL);
        assert_eq!(
            blink.until_next_change(dark + Duration::from_millis(250)),
            Duration::from_millis(350)
        );
    }

    #[test]
    fn only_a_blinking_cursor_in_a_pane_with_the_keyboard_goes_dark() {
        assert!(!shows_cursor(true, true, false));
        assert!(shows_cursor(true, true, true));
        assert!(shows_cursor(true, false, false));
        assert!(shows_cursor(false, true, false));
    }
}
