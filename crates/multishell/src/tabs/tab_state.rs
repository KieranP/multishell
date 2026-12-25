//! A tab's state dot, on its glyph's corner; a click on it clears the state
//! without showing the tab. See tabs-and-groups/tab-strip.md.

use multishell_daemon::SessionState;
use multishell_ui::components::corner_badge::CornerBadgeLayout;
use multishell_ui::components::state_dot::StateDotKind;
use multishell_ui::theme::InterfaceColorKey;

/// How far the clear target reaches past the glyph where no badge does.
const CLEAR_TARGET_MARGIN: f32 = 2.0;

pub(crate) fn dot_kind(state: SessionState) -> StateDotKind {
    match state {
        SessionState::Running => StateDotKind::OrbitingArc,
        SessionState::Waiting => StateDotKind::RingAroundDot,
        SessionState::Done => StateDotKind::Filled,
        SessionState::Failed => StateDotKind::Square,
    }
}

/// The colour's key in the theme's `states` area.
pub(crate) fn dot_color_key(state: SessionState) -> InterfaceColorKey {
    match state {
        SessionState::Running => InterfaceColorKey::Working,
        SessionState::Waiting => InterfaceColorKey::Waiting,
        SessionState::Done => InterfaceColorKey::Done,
        SessionState::Failed => InterfaceColorKey::Failed,
    }
}

/// The clear target's reach past each side of the glyph, so the whole badge
/// takes the click.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ClearTargetReach {
    pub(super) top: f32,
    pub(super) left: f32,
    pub(super) bottom: f32,
    pub(super) right: f32,
}

pub(super) fn clear_target_reach(badge: CornerBadgeLayout) -> ClearTargetReach {
    ClearTargetReach {
        top: CLEAR_TARGET_MARGIN,
        left: CLEAR_TARGET_MARGIN,
        bottom: badge.overhang_bottom.max(CLEAR_TARGET_MARGIN),
        right: badge.overhang_right.max(CLEAR_TARGET_MARGIN),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn working_orbits_waiting_rings_a_dot_done_is_a_dot_and_failed_a_square() {
        assert_eq!(dot_kind(SessionState::Running), StateDotKind::OrbitingArc);
        assert_eq!(dot_kind(SessionState::Waiting), StateDotKind::RingAroundDot);
        assert_eq!(dot_kind(SessionState::Done), StateDotKind::Filled);
        assert_eq!(dot_kind(SessionState::Failed), StateDotKind::Square);
    }

    #[test]
    fn each_state_takes_its_own_colour() {
        assert_eq!(
            dot_color_key(SessionState::Running),
            InterfaceColorKey::Working
        );
        assert_eq!(
            dot_color_key(SessionState::Waiting),
            InterfaceColorKey::Waiting
        );
        assert_eq!(dot_color_key(SessionState::Done), InterfaceColorKey::Done);
        assert_eq!(
            dot_color_key(SessionState::Failed),
            InterfaceColorKey::Failed
        );
    }

    #[test]
    fn the_clear_target_reaches_as_far_as_the_badge_and_two_points_elsewhere() {
        let badge = CornerBadgeLayout::on_glyph(15.0, 1.3);
        let reach = clear_target_reach(badge);
        assert_eq!((reach.top, reach.left), (2.0, 2.0));
        assert_eq!(reach.bottom, badge.overhang_bottom);
        assert_eq!(reach.right, badge.overhang_right);
        let tiny = CornerBadgeLayout {
            overhang_right: 1.0,
            overhang_bottom: 0.5,
            ..badge
        };
        let reach = clear_target_reach(tiny);
        assert_eq!((reach.bottom, reach.right), (2.0, 2.0));
    }
}
