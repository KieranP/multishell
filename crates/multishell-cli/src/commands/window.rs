//! `window size`, `full-screen`, `sidebar-width` and `panel-width`.

use multishell_daemon::control::{ControlRequest, ResizablePanel};

use super::WINDOW;
use crate::Environment;
use crate::control::ask;
use crate::outcome::{Outcome, UsageError};
use crate::usage::{misread_words, needs_a_subcommand};

/// Past what any screen nears: `inf` and `1e300` never reach the platform.
const LONGEST_SIDE_POINTS: f64 = 100_000.0;

pub(super) fn run_window(arguments: &[String], environment: &Environment) -> Outcome {
    ask(&window_request(arguments)?, environment)
}

fn window_request(arguments: &[String]) -> Result<ControlRequest, UsageError> {
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    Ok(match words.as_slice() {
        [] => return Err(needs_a_subcommand(WINDOW)),
        ["size", width, height] => ControlRequest::ResizeWindow {
            width: points(width)?,
            height: points(height)?,
        },
        ["full-screen", "on"] => ControlRequest::SetFullScreen { on: true },
        ["full-screen", "off"] => ControlRequest::SetFullScreen { on: false },
        ["sidebar-width", width] => ControlRequest::SetPanelWidth {
            panel: ResizablePanel::Sidebar,
            width: points(width)?,
        },
        ["panel-width", width] => ControlRequest::SetPanelWidth {
            panel: ResizablePanel::FilesPanel,
            width: points(width)?,
        },
        [subcommand, ..] => return Err(misread_words(WINDOW, subcommand)),
    })
}

fn points(text: &str) -> Result<f64, UsageError> {
    text.parse()
        .ok()
        .filter(|points| (1.0..=LONGEST_SIDE_POINTS).contains(points))
        .ok_or_else(|| {
            UsageError::new(format!(
                "a width or height is 1 to {LONGEST_SIDE_POINTS} points, not {text}"
            ))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{usage_message, words};

    #[test]
    fn a_misread_line_is_told_what_its_subcommand_takes_and_a_bad_side_what_a_side_is() {
        let refusal = |line: &[&str]| usage_message(run_window(&words(line), &Environment::new()));
        assert_eq!(refusal(&["size", "3"]), "window size takes WIDTH HEIGHT");
        assert_eq!(
            refusal(&["full-screen", "maybe"]),
            "window full-screen takes on|off"
        );
        assert_eq!(
            refusal(&["size", "0", "800"]),
            "a width or height is 1 to 100000 points, not 0"
        );
    }

    #[test]
    fn a_side_is_a_number_of_points_from_one_to_a_hundred_thousand() {
        assert_eq!(points("1280"), Ok(1280.0));
        assert_eq!(points("800.5"), Ok(800.5));
        for text in ["inf", "0", "1e300", "NaN", "-5", "wide"] {
            assert!(points(text).is_err(), "{text}");
        }
    }

    #[test]
    fn full_screen_takes_only_on_or_off_and_a_width_only_points() {
        let request = |line: &[&str]| window_request(&words(line));
        assert_eq!(
            request(&["full-screen", "off"]),
            Ok(ControlRequest::SetFullScreen { on: false })
        );
        for line in [
            &["full-screen", "maybe"][..],
            &["full-screen"],
            &["full-screen", "on", "now"],
            &["sidebar-width", "wide"],
            &["panel-width", "0"],
            &["panel-width"],
        ] {
            assert!(request(line).is_err(), "{line:?}");
        }
    }
}
