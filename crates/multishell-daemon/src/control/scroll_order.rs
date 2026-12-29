//! What `multishell debug scroll` asks: the view to turn the wheel over, how fast and how long.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::window_orders::ResizablePanel;
use super::wire_uuid;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScrollOrder {
    pub target: ScrollTarget,
    /// Towards the end of what is scrolled, or its start below zero.
    #[serde(rename = "pointsPerSecond")]
    pub points_per_second: f64,
    pub seconds: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScrollTarget {
    Panel {
        #[serde(rename = "_0")]
        panel: ResizablePanel,
    },
    /// A file or All changes tab.
    Tab {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    Pane {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
}

impl ScrollOrder {
    pub const FASTEST_POINTS_PER_SECOND: f64 = 100_000.0;
    /// Within the half minute the helper waits for an answer.
    pub const LONGEST_SECONDS: f64 = 20.0;

    /// `None` for no time at all or more than the longest.
    pub fn duration(&self) -> Option<Duration> {
        (self.seconds > 0.0 && self.seconds <= Self::LONGEST_SECONDS)
            .then(|| Duration::from_secs_f64(self.seconds))
    }

    pub fn is_speed_usable(&self) -> bool {
        self.points_per_second != 0.0
            && self.points_per_second.abs() <= Self::FASTEST_POINTS_PER_SECOND
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::ControlRequest;

    fn sidebar(points_per_second: f64, seconds: f64) -> ScrollOrder {
        ScrollOrder {
            target: ScrollTarget::Panel {
                panel: ResizablePanel::Sidebar,
            },
            points_per_second,
            seconds,
        }
    }

    #[test]
    fn a_scroll_names_its_view_speed_and_seconds_on_the_wire() {
        let id = Uuid::from_u128(0xABCD);
        let id_text = "00000000-0000-0000-0000-00000000ABCD";
        let over = |target| ScrollOrder {
            target,
            ..sidebar(-3000.0, 2.5)
        };
        for (order, target) in [
            (
                sidebar(-3000.0, 2.5),
                r#"{"panel":{"_0":"sidebar"}}"#.to_owned(),
            ),
            (
                over(ScrollTarget::Tab { id }),
                format!(r#"{{"tab":{{"id":"{id_text}"}}}}"#),
            ),
            (
                over(ScrollTarget::Pane { id }),
                format!(r#"{{"pane":{{"id":"{id_text}"}}}}"#),
            ),
        ] {
            let request = ControlRequest::ScrollView { order };
            let line = format!(
                r#"{{"request":{{"scrollView":{{"_0":{{"pointsPerSecond":-3000,"seconds":2.5,"target":{target}}}}}}},"v":1}}"#
            );
            assert_eq!(request.encoded_line().unwrap(), format!("{line}\n"));
            assert_eq!(ControlRequest::parse(&line), Some(request));
        }
    }

    #[test]
    fn a_scroll_lasts_some_time_within_the_helpers_wait_and_moves_at_a_speed_a_view_can_take() {
        assert_eq!(
            sidebar(1.0, 0.25).duration(),
            Some(Duration::from_millis(250))
        );
        assert_eq!(sidebar(1.0, 20.0).duration(), Some(Duration::from_secs(20)));
        for seconds in [0.0, -1.0, 20.1, 1e300, f64::NAN, f64::INFINITY] {
            assert_eq!(sidebar(1.0, seconds).duration(), None, "{seconds}");
        }
        for speed in [1.0, -1.0, 100_000.0, -100_000.0] {
            assert!(sidebar(speed, 1.0).is_speed_usable(), "{speed}");
        }
        for speed in [0.0, 100_001.0, -1e300, f64::NAN] {
            assert!(!sidebar(speed, 1.0).is_speed_usable(), "{speed}");
        }
    }
}
