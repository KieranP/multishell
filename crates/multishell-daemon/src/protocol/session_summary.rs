//! The words of a session's or a worktree's dot: its state, what goes with it, and its news.

use std::path::PathBuf;
use std::time::Duration;

use multishell_core::shared::command_word::CommandWord;
use serde::{Deserialize, Serialize};

use crate::control::ReportedState;

/// What a session's dot says. No state is the absence of one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    /// A command is working. About the process, so it stays while the pane
    /// is looked at.
    Running,
    /// Waiting for the user. About the process too, so only its source clears it.
    Waiting,
    /// Finished since the pane was last looked at; looking clears it.
    Done,
    /// Finished badly; it survives being looked at, a glance not being acting.
    Failed,
}

impl SessionState {
    /// A worktree with several sessions shows this one: a failure above a
    /// question, since a question answered still leaves the failure.
    pub fn most_urgent(states: impl IntoIterator<Item = SessionState>) -> Option<SessionState> {
        states.into_iter().max_by_key(|state| match state {
            SessionState::Done => 0,
            SessionState::Running => 1,
            SessionState::Waiting => 2,
            SessionState::Failed => 3,
        })
    }

    /// As a report of it spells it.
    pub fn word(self) -> &'static str {
        match self {
            SessionState::Running => ReportedState::Running,
            SessionState::Waiting => ReportedState::Attention,
            SessionState::Done => ReportedState::Done,
            SessionState::Failed => ReportedState::Error,
        }
        .word()
    }
}

/// What a session's shell, terminal, program and agent last said of it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSummary {
    /// The title the program last set; `None` where it set none or cleared it.
    pub title: Option<String>,
    /// The directory the shell last reported.
    #[serde(with = "multishell_core::shared::wire_path::option")]
    pub directory: Option<PathBuf>,
    pub state: Option<SessionState>,
    pub detail: StateDetail,
    /// The catalogue agent at the prompt: a program holding the pane, else one whose hooks reported
    /// while its process is up, else one typed there, else the agent the pane was opened as.
    pub agent: Option<String>,
    /// An agent, not a plain command, reported Working: what a close or a
    /// quit asks the user about.
    pub is_agent_working: bool,
    /// The conversation the pane's own agent last reported, which a
    /// relaunch resumes by.
    pub conversation: Option<String>,
    /// Where the pane's action stands; `None` for a pane opened without one.
    pub action_run: Option<ActionRun>,
}

/// A project action's own run, from its launch to its end mark, apart from
/// the state of whatever its tab's shell runs after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionRun {
    /// How long before sending it was launched.
    Running {
        age: Duration,
    },
    Ended,
}

/// What a pane's or a worktree's dot says beyond its state.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateDetail {
    /// How long before sending the state last changed; a duration rather
    /// than a time, so a remote host's clock does not matter.
    pub age: Option<Duration>,
    /// The words the report gave with the state, while that state stands.
    pub message: Option<String>,
    /// The agent waits on its own question, which the app words in place
    /// of `message`.
    pub asks_question: bool,
    /// The workers out, oldest first.
    pub workers: Vec<WorkerSummary>,
}

/// One worker an agent has out; see docs/design/agents/subagents.md.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerSummary {
    pub id: String,
    /// What the agent calls the kind, where a report said.
    pub kind: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    /// The worker that launched it, drawn above it.
    pub parent: Option<String>,
    /// How long before sending it started.
    pub age: Option<Duration>,
    /// How many workers share its place, above one only for unnamed ones.
    pub occurrences: u32,
    /// A shell the agent backgrounded, counted apart from subagents.
    pub is_shell: bool,
    /// Killed or failed, drawn so until swept.
    pub has_failed: bool,
}

/// A change of a dot worth telling the user of, once, as it happens. The
/// app decides whether it raises a banner.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StateNews {
    pub state: SessionState,
    pub message: Option<String>,
    /// How long the finished command ran, where its source counted it.
    pub duration: Option<Duration>,
    /// Another report about the same thing raises the banner.
    pub is_silent: bool,
    /// The agent waits on its own question, which the app words.
    pub asks_question: bool,
}

#[cfg(test)]
mod tests {
    use super::SessionState::{self, *};

    #[test]
    fn the_most_urgent_state_wins_with_a_failure_above_a_question() {
        assert_eq!(
            SessionState::most_urgent([Done, Waiting, Running]),
            Some(Waiting)
        );
        assert_eq!(SessionState::most_urgent([Waiting, Failed]), Some(Failed));
        assert_eq!(SessionState::most_urgent([Done, Running]), Some(Running));
        assert_eq!(SessionState::most_urgent([]), None);
    }
}
