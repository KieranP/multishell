//! `debug scroll`: the wheel turned over one view, and how its frames came.

use multishell_daemon::control::{ControlRequest, ResizablePanel, ScrollOrder, ScrollTarget};

use crate::Environment;
use crate::arguments::{positionals, tab_or_pane_id};
use crate::command_options::CommandOptions;
use crate::control::{ask, ask_once_read};
use crate::outcome::{Outcome, UsageError};

/// A brisk two-finger scroll.
const USUAL_POINTS_PER_SECOND: f64 = 3_000.0;
const USUAL_SECONDS: f64 = 3.0;

pub(super) fn run_scroll(arguments: &[String], environment: &Environment) -> Outcome {
    let order = scroll_order(arguments)?;
    let target = order.target;
    let request = ControlRequest::ScrollView { order };
    match target {
        ScrollTarget::Tab { id } => ask_once_read(&request, Some(id), environment),
        ScrollTarget::Panel { .. } | ScrollTarget::Pane { .. } => ask(&request, environment),
    }
}

fn scroll_order(arguments: &[String]) -> Result<ScrollOrder, UsageError> {
    let (words, option_words) = positionals(arguments);
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let target = match words.as_slice() {
        ["sidebar"] => ScrollTarget::Panel {
            panel: ResizablePanel::Sidebar,
        },
        ["files-panel"] => ScrollTarget::Panel {
            panel: ResizablePanel::FilesPanel,
        },
        ["tab", id] => ScrollTarget::Tab {
            id: tab_or_pane_id(id)?,
        },
        ["pane", id] => ScrollTarget::Pane {
            id: tab_or_pane_id(id)?,
        },
        _ => {
            let needs = "debug scroll needs one of: sidebar, files-panel, tab TAB_ID, pane PANE_ID";
            return Err(UsageError::new(needs));
        }
    };
    let options = CommandOptions::parse(&option_words, &["speed", "seconds"], &["up"])?;
    let speed = options.double("speed")?.unwrap_or(USUAL_POINTS_PER_SECOND);
    let order = ScrollOrder {
        target,
        points_per_second: if options.has("up") { -speed } else { speed },
        seconds: options.double("seconds")?.unwrap_or(USUAL_SECONDS),
    };
    if speed < 0.0 || !order.is_speed_usable() {
        let takes = format!(
            "--speed takes points a second above zero, {} at most",
            ScrollOrder::FASTEST_POINTS_PER_SECOND
        );
        return Err(UsageError::new(takes));
    }
    if order.duration().is_none() {
        let takes = format!(
            "--seconds takes seconds above zero, {} at most",
            ScrollOrder::LONGEST_SECONDS
        );
        return Err(UsageError::new(takes));
    }
    Ok(order)
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::test_support::words_of;

    const ID: &str = "E621E1F8-C36C-495A-93FC-0C247A3E6E5F";

    fn order(line: &str) -> Result<ScrollOrder, String> {
        scroll_order(&words_of(line)).map_err(|error| error.message)
    }

    #[test]
    fn a_scroll_names_its_view_and_goes_down_at_three_thousand_points_a_second_for_three() {
        let id = Uuid::parse_str(ID).unwrap();
        let panel = |panel| ScrollTarget::Panel { panel };
        for (line, target) in [
            ("sidebar".to_owned(), panel(ResizablePanel::Sidebar)),
            ("files-panel".to_owned(), panel(ResizablePanel::FilesPanel)),
            (format!("tab {ID}"), ScrollTarget::Tab { id }),
            (format!("pane {ID}"), ScrollTarget::Pane { id }),
        ] {
            assert_eq!(
                order(&line),
                Ok(ScrollOrder {
                    target,
                    points_per_second: 3_000.0,
                    seconds: 3.0,
                })
            );
        }
    }

    #[test]
    fn up_turns_the_speed_round_and_speed_and_seconds_are_taken_as_given() {
        let order = order("sidebar --up --speed 1200.5 --seconds 0.5").unwrap();
        assert_eq!(order.points_per_second, -1_200.5);
        assert_eq!(order.seconds, 0.5);
    }

    #[test]
    fn a_scroll_of_nothing_or_at_no_speed_or_past_the_longest_wait_is_a_usage_error() {
        let needs = "debug scroll needs one of: sidebar, files-panel, tab TAB_ID, pane PANE_ID";
        for line in ["", "board", "tab", "sidebar files-panel"] {
            assert_eq!(order(line).unwrap_err(), needs, "{line}");
        }
        for speed in ["0", "-5", "100001", "inf", "NaN"] {
            assert_eq!(
                order(&format!("sidebar --speed {speed}")).unwrap_err(),
                "--speed takes points a second above zero, 100000 at most",
                "{speed}"
            );
        }
        for seconds in ["0", "-1", "21", "NaN"] {
            assert_eq!(
                order(&format!("sidebar --seconds {seconds}")).unwrap_err(),
                "--seconds takes seconds above zero, 20 at most",
                "{seconds}"
            );
        }
    }
}
