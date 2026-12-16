//! How a strip moves: a tab sliding to the place a drag gave it, and the
//! strip scrolling to a tab brought into view.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use multishell_core::model::tabs::TabId;

const SLIDE_TIME: Duration = Duration::from_millis(140);
const SCROLL_TIME: Duration = Duration::from_millis(160);

/// One distance on its way to another, fast at first and slowing to a stop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Glide {
    from: f32,
    to: f32,
    began: Instant,
    lasts: Duration,
}

impl Glide {
    pub(super) fn scrolling(from: f32, to: f32, now: Instant) -> Glide {
        Glide {
            from,
            to,
            began: now,
            lasts: SCROLL_TIME,
        }
    }

    pub(super) fn at(self, now: Instant) -> f32 {
        let passed = now.saturating_duration_since(self.began).as_secs_f32();
        let left = 1.0 - (passed / self.lasts.as_secs_f32()).min(1.0);
        self.to + (self.from - self.to) * left * left
    }

    pub(super) fn is_over(self, now: Instant) -> bool {
        now.saturating_duration_since(self.began) >= self.lasts
    }
}

/// The tabs a shuffle moved that are not yet drawn in their new places.
#[derive(Debug, Default)]
pub(super) struct TabSlides(HashMap<TabId, Glide>);

impl TabSlides {
    /// Each tab `after` puts elsewhere sets off from where it is drawn now.
    pub(super) fn shuffled(
        &mut self,
        before: &[TabId],
        after: &[TabId],
        tab_width: f32,
        now: Instant,
    ) {
        for (index, tab) in after.iter().enumerate() {
            let Some(was) = before.iter().position(|it| it == tab) else {
                continue;
            };
            if was != index {
                let moved = (was as f32 - index as f32) * tab_width;
                let glide = Glide {
                    from: self.displacement(*tab, now) + moved,
                    to: 0.0,
                    began: now,
                    lasts: SLIDE_TIME,
                };
                self.0.insert(*tab, glide);
            }
        }
    }

    /// How far right of its place a tab is drawn.
    pub(super) fn displacement(&self, tab: TabId, now: Instant) -> f32 {
        self.0.get(&tab).map_or(0.0, |glide| glide.at(now))
    }

    pub(super) fn forget_finished(&mut self, now: Instant) {
        self.0.retain(|_, glide| !glide.is_over(now));
    }

    pub(super) fn is_moving(&self) -> bool {
        !self.0.is_empty()
    }

    pub(super) fn stop(&mut self) {
        self.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_glide_covers_most_of_its_distance_early_and_stops_where_it_was_sent() {
        let began = Instant::now();
        let glide = Glide::scrolling(100.0, 20.0, began);
        assert_eq!(glide.at(began), 100.0);
        assert_eq!(glide.at(began + SCROLL_TIME / 2), 40.0);
        assert!(!glide.is_over(began + SCROLL_TIME / 2));
        assert_eq!(glide.at(began + SCROLL_TIME * 3), 20.0);
        assert!(glide.is_over(began + SCROLL_TIME));
    }

    #[test]
    fn a_tab_moved_again_mid_slide_sets_off_from_where_it_is_drawn() {
        let [a, b, c] = std::array::from_fn(|_| TabId::new());
        let began = Instant::now();
        let mut slides = TabSlides::default();
        slides.shuffled(&[a, b, c], &[b, a, c], 100.0, began);
        assert_eq!(slides.displacement(a, began), -100.0);
        assert_eq!(slides.displacement(b, began), 100.0);
        assert_eq!(slides.displacement(c, began), 0.0);

        let halfway = began + SLIDE_TIME / 2;
        slides.shuffled(&[b, a, c], &[a, b, c], 100.0, halfway);
        assert_eq!(slides.displacement(b, halfway), 25.0 - 100.0);

        slides.forget_finished(halfway + SLIDE_TIME);
        assert!(!slides.is_moving());
    }
}
