//! What a session's dot says, from what its shell and terminal report, and
//! who clears what. See Docs/design/terminals/sessions.md.

use crate::control::ReportedState;
use crate::protocol::SessionState;

/// Exit codes past this are signals, usually the user's own Ctrl+C.
const LAST_EXIT_CODE_BEFORE_SIGNALS: i32 = 128;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct StateRules {
    state: Option<SessionState>,
    /// The pane is the one with the keyboard in a window being looked at.
    is_seen: bool,
}

impl StateRules {
    pub(super) fn state(self) -> Option<SessionState> {
        self.state
    }

    /// A bell or a title: something happened, not what. It never covers a
    /// state the shell reported, and in a pane being looked at it says nothing.
    pub(super) fn note_activity(&mut self) {
        if self.state.is_none() && !self.is_seen {
            self.state = Some(SessionState::Done);
        }
    }

    /// Working is about the process, so it stands while the user looks.
    pub(super) fn note_command_started(&mut self) {
        self.state = Some(SessionState::Running);
    }

    /// A prompt over a command that never ended, as after `exec zsh`, says
    /// nothing runs; whether it finished well is unknown, so nothing replaces it.
    pub(super) fn note_prompt_started(&mut self) {
        if self.is_underway() {
            self.state = None;
        }
    }

    /// A report over the helper's socket, from a hook or the shell's own
    /// integration: idle clears, a finish lands as the shell's own does.
    pub(super) fn note_report(&mut self, reported: ReportedState) {
        match reported {
            ReportedState::Idle => self.state = None,
            ReportedState::Running => self.state = Some(SessionState::Running),
            ReportedState::Attention => self.state = Some(SessionState::Waiting),
            ReportedState::Done => self.land_finished(SessionState::Done),
            ReportedState::Error => self.land_finished(SessionState::Failed),
        }
    }

    fn is_underway(self) -> bool {
        matches!(
            self.state,
            Some(SessionState::Running | SessionState::Waiting)
        )
    }

    /// The shell's foreground command returned. Failed covers a Done, and
    /// nothing covers a Failed.
    pub(super) fn note_command_finished(&mut self, exit_code: Option<i32>) {
        self.land_finished(finished(exit_code));
    }

    fn land_finished(&mut self, finished: SessionState) {
        match self.state {
            Some(SessionState::Running | SessionState::Waiting) | None => {
                self.state =
                    (!(self.is_seen && finished == SessionState::Done)).then_some(finished);
            }
            Some(SessionState::Done) if finished == SessionState::Failed => {
                self.state = Some(SessionState::Failed);
            }
            Some(SessionState::Done | SessionState::Failed) => {}
        }
    }

    /// Being looked at clears Done alone: a glance is not acting on a failure.
    pub(super) fn set_seen(&mut self, is_seen: bool) {
        self.is_seen = is_seen;
        if is_seen && self.state == Some(SessionState::Done) {
            self.state = None;
        }
    }

    /// The user's own clear, for a dot they have dealt with.
    pub(super) fn clear(&mut self) {
        self.state = None;
    }
}

fn finished(exit_code: Option<i32>) -> SessionState {
    match exit_code {
        Some(code) if code != 0 && code <= LAST_EXIT_CODE_BEFORE_SIGNALS => SessionState::Failed,
        _ => SessionState::Done,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use SessionState::*;

    fn with(state: Option<SessionState>, is_seen: bool) -> StateRules {
        StateRules { state, is_seen }
    }

    #[test]
    fn exit_codes_become_done_or_failed_and_signals_are_not_failures() {
        assert_eq!(finished(Some(0)), Done);
        assert_eq!(finished(None), Done);
        assert_eq!(finished(Some(1)), Failed);
        assert_eq!(finished(Some(127)), Failed);
        assert_eq!(finished(Some(128)), Failed);
        assert_eq!(finished(Some(130)), Done);
    }

    #[test]
    fn activity_marks_an_unseen_pane_done_and_never_covers_a_state() {
        let mut unseen = with(None, false);
        unseen.note_activity();
        assert_eq!(unseen.state(), Some(Done));
        for state in [Running, Failed] {
            let mut stated = with(Some(state), false);
            stated.note_activity();
            assert_eq!(stated.state(), Some(state));
        }
        let mut seen = with(None, true);
        seen.note_activity();
        assert_eq!(seen.state(), None);
    }

    #[test]
    fn a_command_works_until_it_ends_done_or_failed() {
        let mut rules = StateRules::default();
        rules.note_command_started();
        assert_eq!(rules.state(), Some(Running));
        rules.note_command_finished(Some(2));
        assert_eq!(rules.state(), Some(Failed));
        rules.note_command_started();
        rules.note_command_finished(Some(0));
        assert_eq!(rules.state(), Some(Done));
    }

    #[test]
    fn a_command_working_in_a_pane_being_looked_at_still_shows_it() {
        let mut rules = with(None, true);
        rules.note_command_started();
        assert_eq!(rules.state(), Some(Running));
    }

    #[test]
    fn a_done_in_a_pane_being_looked_at_shows_nothing_and_a_failure_still_shows() {
        let mut rules = with(Some(Running), true);
        rules.note_command_finished(Some(0));
        assert_eq!(rules.state(), None);
        let mut rules = with(Some(Running), true);
        rules.note_command_finished(Some(1));
        assert_eq!(rules.state(), Some(Failed));
    }

    #[test]
    fn a_failure_covers_a_done_and_nothing_covers_a_failure() {
        let mut rules = with(Some(Done), false);
        rules.note_command_finished(Some(1));
        assert_eq!(rules.state(), Some(Failed));
        rules.note_command_finished(Some(0));
        assert_eq!(rules.state(), Some(Failed));
        let mut done = with(Some(Done), false);
        done.note_command_finished(Some(0));
        assert_eq!(done.state(), Some(Done));
    }

    #[test]
    fn being_looked_at_clears_done_alone() {
        let mut done = with(Some(Done), false);
        done.set_seen(true);
        assert_eq!(done.state(), None);
        for state in [Running, Failed] {
            let mut rules = with(Some(state), false);
            rules.set_seen(true);
            assert_eq!(rules.state(), Some(state));
        }
    }

    #[test]
    fn a_prompt_over_a_command_that_never_ended_takes_working_away_and_nothing_else() {
        let mut running = with(Some(Running), false);
        running.note_prompt_started();
        assert_eq!(running.state(), None);
        for state in [Done, Failed] {
            let mut rules = with(Some(state), false);
            rules.note_prompt_started();
            assert_eq!(rules.state(), Some(state));
        }
    }

    #[test]
    fn a_report_of_each_state_lands_as_its_dot() {
        let cases = [
            (ReportedState::Running, Some(Running)),
            (ReportedState::Attention, Some(Waiting)),
            (ReportedState::Done, Some(Done)),
            (ReportedState::Error, Some(Failed)),
            (ReportedState::Idle, None),
        ];
        for (reported, expected) in cases {
            let mut rules = with(Some(Running), false);
            rules.note_report(reported);
            assert_eq!(rules.state(), expected, "{reported:?}");
        }
    }

    #[test]
    fn idle_clears_even_a_failure() {
        let mut rules = with(Some(Failed), false);
        rules.note_report(ReportedState::Idle);
        assert_eq!(rules.state(), None);
    }

    #[test]
    fn a_reported_finish_lands_as_the_shells_own_does() {
        let mut seen = with(Some(Waiting), true);
        seen.note_report(ReportedState::Done);
        assert_eq!(seen.state(), None);
        let mut failed = with(Some(Failed), false);
        failed.note_report(ReportedState::Done);
        assert_eq!(failed.state(), Some(Failed));
    }

    #[test]
    fn waiting_survives_being_looked_at_and_ends_with_the_command() {
        let mut rules = with(None, false);
        rules.note_report(ReportedState::Attention);
        rules.set_seen(true);
        rules.note_activity();
        assert_eq!(rules.state(), Some(Waiting));
        rules.note_command_finished(Some(1));
        assert_eq!(rules.state(), Some(Failed));
        let mut at_prompt = with(Some(Waiting), false);
        at_prompt.note_prompt_started();
        assert_eq!(at_prompt.state(), None);
    }

    #[test]
    fn the_users_clear_takes_any_state() {
        for state in [Running, Waiting, Done, Failed] {
            let mut rules = with(Some(state), true);
            rules.clear();
            assert_eq!(rules.state(), None);
        }
    }
}
