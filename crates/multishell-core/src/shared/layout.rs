//! How a tab's splits and a worktree's groups share their space, and where
//! a dragged tab or project lands.

use serde::{Deserialize, Serialize};

use super::swift_case::swift_case_enum;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SplitAxis {
    Horizontal,
    Vertical,
}

/// Where a dragged tab of any kind lands beside the tab or group it was
/// dropped on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TabPlacement {
    After,
    Before,
}

swift_case_enum!(TabPlacement { After => "after", Before => "before" });

/// Where a moved project lands beside another project's row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProjectPlacement {
    Above,
    Below,
}

swift_case_enum!(ProjectPlacement { Above => "above", Below => "below" });

/// A split's or a group's relative share. Zero, or one that is not a number,
/// is a pane nothing can be laid out in.
pub fn is_usable_weight(weight: f64) -> bool {
    weight.is_finite() && weight > 0.0
}

/// A group's weight, an equal share standing in for an unusable one; a
/// split resets its whole list over one instead.
pub fn usable_weight(weight: f64) -> f64 {
    if is_usable_weight(weight) {
        weight
    } else {
        1.0
    }
}

/// Each usable, and their sum a number too, or every side lays out at zero.
pub fn all_weights_usable(weights: &[f64]) -> bool {
    weights.iter().all(|it| is_usable_weight(*it)) && weights.iter().sum::<f64>().is_finite()
}

/// `weights` where there is one per child, else equal shares: indexed by
/// child, a list that does not line up would drop panes.
pub fn aligned_weights(weights: &[f64], count: usize) -> Vec<f64> {
    if weights.len() == count {
        weights.to_vec()
    } else {
        equal_weights(count)
    }
}

pub fn equal_weights(count: usize) -> Vec<f64> {
    vec![1.0; count]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_axis_is_saved_as_its_lower_case_name() {
        assert_eq!(
            serde_json::to_string(&SplitAxis::Horizontal).unwrap(),
            r#""horizontal""#
        );
        assert_eq!(
            serde_json::from_str::<SplitAxis>(r#""vertical""#).unwrap(),
            SplitAxis::Vertical
        );
    }

    #[test]
    fn a_placement_travels_as_the_swift_build_wrote_it() {
        assert_eq!(
            serde_json::to_string(&TabPlacement::Before).unwrap(),
            r#"{"before":{}}"#
        );
        assert_eq!(
            serde_json::from_str::<ProjectPlacement>(r#"{"below":{}}"#).unwrap(),
            ProjectPlacement::Below
        );
    }

    #[test]
    fn a_weight_that_is_no_share_is_replaced() {
        assert_eq!(usable_weight(2.5), 2.5);
        for unusable in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(usable_weight(unusable), 1.0);
        }
        assert!(all_weights_usable(&[1.0, 2.0]));
        assert!(!all_weights_usable(&[1.0, 0.0]));
        assert!(!all_weights_usable(&[f64::MAX, f64::MAX]));
    }

    #[test]
    fn weights_that_do_not_line_up_with_the_children_become_equal_shares() {
        assert_eq!(aligned_weights(&[1.0, 3.0], 2), [1.0, 3.0]);
        assert_eq!(aligned_weights(&[1.0, 3.0], 3), [1.0, 1.0, 1.0]);
    }
}
