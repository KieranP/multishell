//! How a view goes to a new place: a tab or a row sliding to the one a drag
//! gave it, and a strip scrolling to a tab brought into view.

use std::collections::HashMap;
use std::hash::Hash;
use std::time::{Duration, Instant};

const SLIDE_TIME: Duration = Duration::from_millis(140);
const SCROLL_TIME: Duration = Duration::from_millis(160);

/// One distance on its way to another, fast at first and slowing to a stop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glide {
    from: f32,
    to: f32,
    began: Instant,
    lasts: Duration,
}

impl Glide {
    pub fn scrolling(from: f32, to: f32, now: Instant) -> Glide {
        Glide {
            from,
            to,
            began: now,
            lasts: SCROLL_TIME,
        }
    }

    pub fn at(self, now: Instant) -> f32 {
        let passed = now.saturating_duration_since(self.began).as_secs_f32();
        let left = 1.0 - (passed / self.lasts.as_secs_f32()).min(1.0);
        self.to + (self.from - self.to) * left * left
    }

    pub fn is_over(self, now: Instant) -> bool {
        now.saturating_duration_since(self.began) >= self.lasts
    }
}

/// Those of a line of tabs or rows a shuffle moved, not yet drawn in their new places.
#[derive(Debug)]
pub struct Slides<Id>(HashMap<Id, Glide>);

impl<Id> Default for Slides<Id> {
    fn default() -> Slides<Id> {
        Slides(HashMap::new())
    }
}

impl<Id: Copy + Eq + Hash> Slides<Id> {
    /// Each one `after` puts elsewhere sets off from where it is drawn now.
    pub fn shuffled(
        &mut self,
        before: &[Id],
        after: &[Id],
        length_of: impl Fn(Id) -> f32,
        now: Instant,
    ) {
        let start_of = |index: usize, order: &[Id]| -> f32 {
            order.iter().take(index).map(|id| length_of(*id)).sum()
        };
        for (index, id) in after.iter().enumerate() {
            let Some(was) = before.iter().position(|it| it == id) else {
                continue;
            };
            if was != index {
                let moved = start_of(was, before) - start_of(index, after);
                let glide = Glide {
                    from: self.displacement(*id, now) + moved,
                    to: 0.0,
                    began: now,
                    lasts: SLIDE_TIME,
                };
                self.0.insert(*id, glide);
            }
        }
    }

    /// How far past its place, right or down, one is drawn.
    pub fn displacement(&self, id: Id, now: Instant) -> f32 {
        self.0.get(&id).map_or(0.0, |glide| glide.at(now))
    }

    pub fn forget_finished(&mut self, now: Instant) {
        self.0.retain(|_, glide| !glide.is_over(now));
    }

    pub fn is_moving(&self) -> bool {
        !self.0.is_empty()
    }

    pub fn stop(&mut self) {
        self.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use multishell_core::model::tabs::TabId;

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
        let mut slides = Slides::default();
        slides.shuffled(&[a, b, c], &[b, a, c], |_| 100.0, began);
        assert_eq!(slides.displacement(a, began), -100.0);
        assert_eq!(slides.displacement(b, began), 100.0);
        assert_eq!(slides.displacement(c, began), 0.0);

        let halfway = began + SLIDE_TIME / 2;
        slides.shuffled(&[b, a, c], &[a, b, c], |_| 100.0, halfway);
        assert_eq!(slides.displacement(b, halfway), 25.0 - 100.0);

        slides.forget_finished(halfway + SLIDE_TIME);
        assert!(!slides.is_moving());
    }

    #[test]
    fn a_row_sets_off_as_far_as_the_rows_it_passed_are_tall() {
        let began = Instant::now();
        let mut slides = Slides::default();
        let height_of = |row: char| if row == 'b' { 50.0 } else { 30.0 };

        slides.shuffled(&['a', 'b', 'c'], &['b', 'c', 'a'], height_of, began);

        let drawn = ['a', 'b', 'c'].map(|row| slides.displacement(row, began));
        assert_eq!(drawn, [-80.0, 30.0, 30.0]);
    }
}
