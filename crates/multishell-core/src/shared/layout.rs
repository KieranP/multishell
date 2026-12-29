//! How a tab's splits and a worktree's groups share their space, and where
//! a dragged tab or project lands.

use serde::{Deserialize, Serialize};

use super::empty_object_enum::empty_object_enum;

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

empty_object_enum!(TabPlacement { After => "after", Before => "before" });

/// Where a moved project lands beside another project's row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProjectPlacement {
    Above,
    Below,
}

empty_object_enum!(ProjectPlacement { Above => "above", Below => "below" });

/// The weight of a side nobody has resized.
pub(crate) const EQUAL_SHARE: f64 = 1.0;

/// A split's or a group's relative share. Zero, or one that is not a number,
/// is a pane nothing can be laid out in.
fn is_usable_weight(weight: f64) -> bool {
    weight.is_finite() && weight > 0.0
}

/// A group's weight, an equal share standing in for an unusable one; a
/// split resets its whole list over one instead.
pub(crate) fn usable_weight(weight: f64) -> f64 {
    if is_usable_weight(weight) {
        weight
    } else {
        EQUAL_SHARE
    }
}

/// Each usable, and their sum a number too, or every side lays out at zero.
pub fn all_weights_usable(weights: &[f64]) -> bool {
    weights.iter().all(|it| is_usable_weight(*it)) && weights.iter().sum::<f64>().is_finite()
}

pub fn equal_weights(count: usize) -> Vec<f64> {
    vec![EQUAL_SHARE; count]
}

/// Each side's length, `available` shared by weight, or evenly where the
/// weights sum to nothing.
pub fn split_sizes(weights: &[f64], available: f64) -> Vec<f64> {
    let total: f64 = weights.iter().sum();
    weights
        .iter()
        .map(|weight| {
            if total > 0.0 {
                available * (weight / total)
            } else {
                available / weights.len() as f64
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sides_share_the_length_by_weight_and_evenly_where_the_weights_are_nothing() {
        assert_eq!(split_sizes(&[1.0, 3.0], 600.0), [150.0, 450.0]);
        assert_eq!(split_sizes(&[2.0, 2.0, 2.0], 600.0), [200.0, 200.0, 200.0]);
        assert_eq!(split_sizes(&[0.0, 0.0], 600.0), [300.0, 300.0]);
        assert!(split_sizes(&[], 600.0).is_empty());
    }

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
    fn a_placement_travels_as_its_word_over_an_empty_object() {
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
}
