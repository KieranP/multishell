//! The dot a session's state is drawn as, wherever one is; `spoken` has its words.

use gpui::{AnyElement, Hsla};
use multishell_daemon::SessionState;
use multishell_ui::components::state_dot::{StateDotKind, state_dot};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

pub(crate) fn dot_kind(state: SessionState) -> StateDotKind {
    match state {
        SessionState::Running => StateDotKind::OrbitingArc,
        SessionState::Waiting => StateDotKind::RingAroundDot,
        SessionState::Done => StateDotKind::Filled,
        SessionState::Failed => StateDotKind::Square,
    }
}

/// The colour's key in the theme's `states` area.
fn dot_color_key(state: SessionState) -> InterfaceColorKey {
    match state {
        SessionState::Running => InterfaceColorKey::Working,
        SessionState::Waiting => InterfaceColorKey::Waiting,
        SessionState::Done => InterfaceColorKey::Done,
        SessionState::Failed => InterfaceColorKey::Failed,
    }
}

pub(crate) fn state_color(state: SessionState, theme: &Theme) -> Hsla {
    theme.interface_color(dot_color_key(state), InterfaceSection::States)
}

pub(crate) fn session_state_dot(state: SessionState, diameter: f32, theme: &Theme) -> AnyElement {
    state_dot(dot_kind(state), state_color(state, theme), diameter)
}

/// A worktree's most urgent state, or a ring in `idle` where it has none.
pub(crate) fn worktree_dot(state: Option<SessionState>, idle: Hsla, theme: &Theme) -> AnyElement {
    let diameter = theme.state_dot_diameter();
    match state {
        None => state_dot(StateDotKind::Ring, idle, diameter),
        Some(state) => session_state_dot(state, diameter, theme),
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
}
