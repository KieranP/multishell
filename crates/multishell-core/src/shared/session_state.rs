//! What a terminal's occupant says about itself: the words a report and a
//! notification setting spell its state with.

use serde::{Deserialize, Serialize};

/// A pane's state. Runtime only; `Idle` is the absence of a state, reported
/// only to clear one. Declared in the order the helper's usage lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionState {
    Idle,
    /// An agent or a command is working. About the process: stays while the
    /// tab is shown, clears on the next report or when the process is gone.
    Running,
    /// Waiting for the user. A question seen but unanswered is still
    /// waiting, so only the source clears it.
    Attention,
    /// Finished since the pane was last seen. About the user: the pane
    /// focused in a window looked at clears it; another on screen does not.
    Done,
    /// Finished badly since the pane was last seen. Unlike Done it survives
    /// being looked at: a glance is not acting. Travels as `error`.
    #[serde(rename = "error")]
    Failed,
}

impl SessionState {
    pub const ALL: [Self; 5] = [
        Self::Idle,
        Self::Running,
        Self::Attention,
        Self::Done,
        Self::Failed,
    ];

    /// The word a report and the helper's command line spell it with.
    pub fn word(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Running => "running",
            Self::Attention => "attention",
            Self::Done => "done",
            Self::Failed => "error",
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|it| it.word() == word)
    }

    /// A tab or worktree with several sessions shows the most urgent. A
    /// failure above a question: a question answered still leaves it.
    fn urgency(self) -> u8 {
        match self {
            Self::Idle => 0,
            Self::Done => 1,
            Self::Running => 2,
            Self::Attention => 3,
            Self::Failed => 4,
        }
    }

    /// `None` for idle, so a map of states never holds an entry meaning
    /// "no entry".
    pub fn non_idle(self) -> Option<Self> {
        (self != Self::Idle).then_some(self)
    }

    /// Done and Failed: about the user rather than a process, so they
    /// outlive the thing that reported them.
    pub fn is_finished(self) -> bool {
        matches!(self, Self::Done | Self::Failed)
    }

    /// Working and Waiting: claims about a process, which go with it.
    pub fn is_underway(self) -> bool {
        matches!(self, Self::Running | Self::Attention)
    }

    /// Whether looking is enough to clear it: Done alone. See
    /// Docs/design/agents/board-and-pane-rows.md.
    pub fn clears_when_seen(self) -> bool {
        self == Self::Done
    }

    /// What a foreground command's exit code says. A code above 128 is a
    /// signal, usually the user's own Ctrl+C, and is not a failure.
    pub fn finished(exit_code: Option<i32>) -> Self {
        match exit_code {
            Some(code) if code != 0 && code <= 128 => Self::Failed,
            _ => Self::Done,
        }
    }

    pub fn most_urgent(states: impl IntoIterator<Item = Self>) -> Option<Self> {
        states
            .into_iter()
            .max_by_key(|it| it.urgency())
            .and_then(Self::non_idle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use SessionState::*;

    #[test]
    fn the_most_urgent_state_wins_and_idle_is_nothing() {
        assert_eq!(
            SessionState::most_urgent([Done, Attention, Running]),
            Some(Attention)
        );
        assert_eq!(SessionState::most_urgent([Done, Running]), Some(Running));
        assert_eq!(SessionState::most_urgent([Running, Failed]), Some(Failed));
        assert_eq!(SessionState::most_urgent([Attention, Failed]), Some(Failed));
        assert_eq!(SessionState::most_urgent([Idle, Done]), Some(Done));
        assert_eq!(SessionState::most_urgent([Idle, Idle]), None);
        assert_eq!(SessionState::most_urgent([Idle]), None);
        assert_eq!(SessionState::most_urgent([]), None);
        assert_eq!(Idle.non_idle(), None);
        assert_eq!(Done.non_idle(), Some(Done));
    }

    #[test]
    fn a_failure_travels_and_is_saved_as_error() {
        assert_eq!(serde_json::to_string(&Failed).unwrap(), r#""error""#);
        assert_eq!(
            serde_json::from_str::<SessionState>(r#""error""#).unwrap(),
            Failed
        );
        for state in SessionState::ALL {
            assert_eq!(
                serde_json::to_string(&state).unwrap(),
                format!("\"{}\"", state.word())
            );
            assert_eq!(SessionState::from_word(state.word()), Some(state));
        }
    }

    #[test]
    fn exit_codes_become_done_or_failed_and_signals_are_not_failures() {
        assert_eq!(SessionState::finished(Some(0)), Done);
        assert_eq!(SessionState::finished(None), Done);
        assert_eq!(SessionState::finished(Some(1)), Failed);
        assert_eq!(SessionState::finished(Some(127)), Failed);
        assert_eq!(SessionState::finished(Some(130)), Done);
        assert!(Failed.is_finished() && Done.is_finished());
        assert!(!Running.is_finished());
        assert!(Running.is_underway() && Attention.is_underway() && !Done.is_underway());
        assert!(Done.clears_when_seen() && !Failed.clears_when_seen());
    }
}
