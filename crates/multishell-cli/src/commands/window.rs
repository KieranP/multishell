//! `window size`, `full-screen`, `sidebar-width` and `panel-width`.

use multishell_daemon::control::{ControlRequest, ResizablePanel};

use super::WINDOW;
use crate::Environment;
use crate::control::ask;
use crate::usage_error::{Outcome, UsageError};

/// Past what any screen nears: `inf` and `1e300` never reach the platform.
const LONGEST_SIDE_POINTS: f64 = 100_000.0;

pub(super) fn run_window(arguments: &[String], environment: &Environment) -> Outcome {
    match window_request(arguments) {
        Some(request) => ask(&request, environment),
        None => Err(UsageError::new(
            "window needs: size WIDTH HEIGHT, sidebar-width WIDTH or panel-width WIDTH, in points, \
             or full-screen on|off",
            WINDOW,
        )
        .into()),
    }
}

fn window_request(arguments: &[String]) -> Option<ControlRequest> {
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["size", width, height] => Some(ControlRequest::ResizeWindow {
            width: points(width)?,
            height: points(height)?,
        }),
        ["full-screen", "on"] => Some(ControlRequest::SetFullScreen { on: true }),
        ["full-screen", "off"] => Some(ControlRequest::SetFullScreen { on: false }),
        ["sidebar-width", width] => Some(ControlRequest::SetPanelWidth {
            panel: ResizablePanel::Sidebar,
            width: points(width)?,
        }),
        ["panel-width", width] => Some(ControlRequest::SetPanelWidth {
            panel: ResizablePanel::FilesPanel,
            width: points(width)?,
        }),
        _ => None,
    }
}

fn points(text: &str) -> Option<f64> {
    text.parse()
        .ok()
        .filter(|points| (1.0..=LONGEST_SIDE_POINTS).contains(points))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage_error::Failure;

    #[test]
    fn a_misread_window_line_lists_every_form_the_swift_helper_did() {
        let arguments = ["size", "0", "800"].map(str::to_owned);
        let Err(Failure::Usage(error)) = run_window(&arguments, &Environment::new()) else {
            panic!("no usage error");
        };
        assert_eq!(
            error.message,
            "window needs: size WIDTH HEIGHT, sidebar-width WIDTH or panel-width WIDTH, \
             in points, or full-screen on|off"
        );
    }

    #[test]
    fn a_side_is_a_number_of_points_from_one_to_a_hundred_thousand() {
        assert_eq!(points("1280"), Some(1280.0));
        assert_eq!(points("800.5"), Some(800.5));
        for text in ["inf", "0", "1e300", "NaN", "-5", "wide"] {
            assert_eq!(points(text), None, "{text}");
        }
    }

    #[test]
    fn full_screen_takes_only_on_or_off_and_a_width_only_points() {
        let request = |words: &[&str]| {
            window_request(
                &words
                    .iter()
                    .map(|word| (*word).to_owned())
                    .collect::<Vec<_>>(),
            )
        };
        assert_eq!(
            request(&["full-screen", "off"]),
            Some(ControlRequest::SetFullScreen { on: false })
        );
        for words in [
            &["full-screen", "maybe"][..],
            &["full-screen"],
            &["full-screen", "on", "now"],
            &["sidebar-width", "wide"],
            &["panel-width", "0"],
            &["panel-width"],
        ] {
            assert_eq!(request(words), None, "{words:?}");
        }
    }
}
