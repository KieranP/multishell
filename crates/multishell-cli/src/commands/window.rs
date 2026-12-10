//! `window size`.

use multishell_daemon::control::ControlRequest;

use super::{WINDOW, not_in_this_build};
use crate::Environment;
use crate::control::ask;
use crate::usage_error::{Outcome, UsageError};

/// Past what any screen nears: `inf` and `1e300` never reach the platform.
const LONGEST_SIDE_POINTS: f64 = 100_000.0;
/// The Swift helper's other `window` subcommands.
const LATER_SUBCOMMANDS: [&str; 3] = ["full-screen", "panel-width", "sidebar-width"];

pub(super) fn run_window(arguments: &[String], environment: &Environment) -> Outcome {
    if let [subcommand, width, height] = arguments
        && subcommand == "size"
        && let (Some(width), Some(height)) = (points(width), points(height))
    {
        return ask(&ControlRequest::ResizeWindow { width, height }, environment);
    }
    if let Some(later) = arguments.first()
        && LATER_SUBCOMMANDS.contains(&later.as_str())
    {
        return Err(not_in_this_build(&format!("{WINDOW} {later}")).into());
    }
    Err(UsageError::new("window needs: size WIDTH HEIGHT, in points", WINDOW).into())
}

fn points(text: &str) -> Option<f64> {
    text.parse()
        .ok()
        .filter(|points| (1.0..=LONGEST_SIDE_POINTS).contains(points))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_side_is_a_number_of_points_from_one_to_a_hundred_thousand() {
        assert_eq!(points("1280"), Some(1280.0));
        assert_eq!(points("800.5"), Some(800.5));
        for text in ["inf", "0", "1e300", "NaN", "-5", "wide"] {
            assert_eq!(points(text), None, "{text}");
        }
    }
}
