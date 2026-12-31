//! Turns wheel and trackpad movement into whole rows by Ghostty's rule
//! (`Surface.scrollCallback`), and says where those rows go.

use libghostty_vt::mouse::Button;
use libghostty_vt::terminal::ScrollViewport;

use super::config::ScrollMultiplier;

/// One axis's movement, kept until it adds up to a cell.
#[derive(Debug, Default)]
pub struct WheelScroll {
    pending_pixels: f32,
}

/// How a wheel event reports its movement, up positive as AppKit's
/// `scrollingDeltaY` and Ghostty's `yoff` are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WheelDelta {
    /// A mouse wheel's lines, as GPUI reports them.
    Lines(f32),
    /// A trackpad's points.
    Points(f32),
}

/// How GPUI's line deltas compare with the notches Ghostty counts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelRule {
    /// GPUI on Linux reports a notch as three lines; AppKit reports one.
    lines_per_notch: f32,
    /// Ghostty on a Mac counts a slow notch, reported as 0.1, as a whole one.
    counts_slow_notch_whole: bool,
}

impl WheelRule {
    const MAC: Self = Self {
        lines_per_notch: 1.0,
        counts_slow_notch_whole: true,
    };
    const LINUX: Self = Self {
        lines_per_notch: 3.0,
        counts_slow_notch_whole: false,
    };

    /// Of the system the app is built for.
    pub const CURRENT: Self = if cfg!(target_os = "macos") {
        Self::MAC
    } else {
        Self::LINUX
    };
}

impl WheelScroll {
    /// Rows to move, up positive. `cell_height` is in device pixels, which
    /// Ghostty measures a trackpad's points against.
    pub fn rows(
        &mut self,
        delta: WheelDelta,
        cell_height: f32,
        multiplier: ScrollMultiplier,
        rule: WheelRule,
    ) -> i32 {
        let cell_height = cell_height.max(1.0);
        let pixels = match delta {
            WheelDelta::Lines(amount) | WheelDelta::Points(amount) if amount == 0.0 => return 0,
            WheelDelta::Lines(lines) => {
                let notches = lines / rule.lines_per_notch;
                let notches = if rule.counts_slow_notch_whole {
                    notches.signum() * notches.abs().max(1.0)
                } else {
                    notches
                };
                notches * cell_height * multiplier.discrete
            }
            WheelDelta::Points(points) => points * multiplier.precision,
        };
        let pending = self.pending_pixels + pixels;
        self.take_whole_cells(pending, cell_height)
    }

    /// Columns to move sideways, right negative as Ghostty counts them; a
    /// notch is one column whatever the multiplier.
    pub fn columns(&mut self, delta: WheelDelta, cell_width: f32, rule: WheelRule) -> i32 {
        match delta {
            WheelDelta::Lines(lines) => (lines / rule.lines_per_notch).round() as i32,
            WheelDelta::Points(points) => {
                let pending = self.pending_pixels + points;
                self.take_whole_cells(pending, cell_width.max(1.0))
            }
        }
    }

    /// The part of a cell left over counts toward the next, or a slow scroll falls behind
    /// the fingers. Ghostty's own app drops it.
    fn take_whole_cells(&mut self, pending: f32, cell_length: f32) -> i32 {
        let cells = (pending / cell_length).trunc();
        self.pending_pixels = pending - cells * cell_length;
        cells as i32
    }
}

/// Ghostty's wheel buttons: four for up, five for down.
pub fn wheel_button(rows: i32) -> Button {
    if rows > 0 { Button::Four } else { Button::Five }
}

/// Ghostty's sideways buttons: six for a positive turn, seven for negative.
pub fn sideways_wheel_button(columns: i32) -> Button {
    if columns > 0 {
        Button::Six
    } else {
        Button::Seven
    }
}

/// The viewport moves against the wheel's sign: up is toward the scrollback,
/// which libghostty counts negative.
pub fn viewport_scroll(rows: i32) -> ScrollViewport {
    ScrollViewport::Delta(-(rows as isize))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL_HEIGHT_AT_2X: f32 = 34.0;

    fn rows(wheel: &mut WheelScroll, delta: WheelDelta, rule: WheelRule) -> i32 {
        wheel.rows(delta, CELL_HEIGHT_AT_2X, ScrollMultiplier::default(), rule)
    }

    #[test]
    fn a_wheel_notch_moves_three_rows_by_default() {
        let mut wheel = WheelScroll::default();
        assert_eq!(rows(&mut wheel, WheelDelta::Lines(1.0), WheelRule::MAC), 3);
        assert_eq!(
            rows(&mut wheel, WheelDelta::Lines(-3.0), WheelRule::LINUX),
            -3
        );
    }

    #[test]
    fn a_slow_notch_on_a_mac_moves_as_far_as_a_whole_one() {
        let mut wheel = WheelScroll::default();
        assert_eq!(rows(&mut wheel, WheelDelta::Lines(0.1), WheelRule::MAC), 3);
        assert_eq!(
            rows(&mut wheel, WheelDelta::Lines(-0.1), WheelRule::MAC),
            -3
        );
    }

    #[test]
    fn a_trackpad_moves_a_row_once_its_points_add_up_to_a_cell_in_device_pixels() {
        let mut wheel = WheelScroll::default();
        assert_eq!(
            rows(&mut wheel, WheelDelta::Points(20.0), WheelRule::LINUX),
            0
        );
        assert_eq!(
            rows(&mut wheel, WheelDelta::Points(20.0), WheelRule::LINUX),
            1
        );
    }

    #[test]
    fn a_trackpad_moves_a_pane_by_its_points_on_either_platform() {
        for rule in [WheelRule::MAC, WheelRule::LINUX] {
            let mut wheel = WheelScroll::default();
            assert_eq!(rows(&mut wheel, WheelDelta::Points(340.0), rule), 10);
            let columns = WheelScroll::default().columns(WheelDelta::Points(160.0), 16.0, rule);
            assert_eq!(columns, 10);
        }
    }

    #[test]
    fn what_is_left_over_after_a_row_or_column_counts_toward_the_next() {
        let mut wheel = WheelScroll::default();
        let points = |points| WheelDelta::Points(points);
        assert_eq!(rows(&mut wheel, points(60.0), WheelRule::LINUX), 1);
        assert_eq!(rows(&mut wheel, points(10.0), WheelRule::LINUX), 1);
        assert_eq!(rows(&mut wheel, points(-60.0), WheelRule::LINUX), -1);
        assert_eq!(rows(&mut wheel, points(-10.0), WheelRule::LINUX), -1);

        let mut sideways = WheelScroll::default();
        assert_eq!(sideways.columns(points(30.0), 16.0, WheelRule::LINUX), 1);
        assert_eq!(sideways.columns(points(2.0), 16.0, WheelRule::LINUX), 1);
    }

    #[test]
    fn a_sideways_notch_moves_one_column_on_either_platform() {
        let mut wheel = WheelScroll::default();
        assert_eq!(
            wheel.columns(WheelDelta::Lines(1.0), 16.0, WheelRule::MAC),
            1
        );
        assert_eq!(
            wheel.columns(WheelDelta::Lines(-3.0), 16.0, WheelRule::LINUX),
            -1
        );
        assert_eq!(
            wheel.columns(WheelDelta::Points(10.0), 16.0, WheelRule::LINUX),
            0
        );
        assert_eq!(
            wheel.columns(WheelDelta::Points(10.0), 16.0, WheelRule::LINUX),
            1
        );
    }

    #[test]
    fn a_wheel_turned_up_reports_button_four_and_scrolls_toward_the_scrollback() {
        assert_eq!(wheel_button(1), Button::Four);
        assert_eq!(wheel_button(-1), Button::Five);
        assert_eq!(sideways_wheel_button(1), Button::Six);
        assert_eq!(sideways_wheel_button(-1), Button::Seven);
        assert_eq!(viewport_scroll(3), ScrollViewport::Delta(-3));
        assert_eq!(viewport_scroll(-2), ScrollViewport::Delta(2));
    }
}
