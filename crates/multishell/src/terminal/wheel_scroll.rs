//! Turns wheel and trackpad movement into whole rows, keeping the fraction a
//! trackpad leaves so slow scrolling still moves.

use super::config::ScrollMultiplier;

#[derive(Debug, Default)]
pub(crate) struct WheelScroll {
    pending_rows: f32,
}

/// How a wheel event reports its movement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum WheelDelta {
    /// A mouse wheel's notches.
    Lines(f32),
    /// A trackpad's points.
    Points(f32),
}

impl WheelScroll {
    /// Rows to move, up positive; the remainder waits for the next event.
    pub(crate) fn rows(
        &mut self,
        delta: WheelDelta,
        cell_height: f32,
        multiplier: ScrollMultiplier,
    ) -> i32 {
        self.pending_rows += match delta {
            WheelDelta::Lines(lines) => lines * multiplier.discrete,
            WheelDelta::Points(points) => points / cell_height.max(1.0) * multiplier.precision,
        };
        let whole = self.pending_rows.trunc();
        self.pending_rows -= whole;
        whole as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wheel_notch_moves_three_rows_by_default() {
        let mut wheel = WheelScroll::default();
        let rows = wheel.rows(WheelDelta::Lines(1.0), 17.0, ScrollMultiplier::default());
        assert_eq!(rows, 3);
    }

    #[test]
    fn a_trackpad_moves_a_row_once_its_points_add_up_to_one() {
        let mut wheel = WheelScroll::default();
        let multiplier = ScrollMultiplier::default();
        assert_eq!(wheel.rows(WheelDelta::Points(10.0), 17.0, multiplier), 0);
        assert_eq!(wheel.rows(WheelDelta::Points(10.0), 17.0, multiplier), 1);
        assert_eq!(wheel.rows(WheelDelta::Points(-30.0), 17.0, multiplier), -1);
    }
}
