//! One report a program in a terminal made about itself through OSC 7501.
//! See docs/design/agents/program-status.md.

use multishell_core::integrations::agents::{self, Agent};

/// The protocol's states; `Clear` is none, the record and every record under it going.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::sessions) enum ProgramState {
    Idle,
    Working,
    Done,
    Blocked,
    Failed,
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::sessions) enum BlockedReason {
    Permission,
    Question,
    Auth,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::sessions) struct ProgramStatus {
    pub(in crate::sessions) state: ProgramState,
    /// What a blocked program needs, where it said.
    pub(in crate::sessions) blocked_reason: Option<BlockedReason>,
    /// `None` for the program's own record, else a child record such as a
    /// background task; a `/` puts one record under another.
    pub(in crate::sessions) record_id: Option<String>,
    /// The program's name for itself, as `claude-code`.
    pub(in crate::sessions) app: Option<String>,
    /// One line for people, cut as a report's is.
    pub(in crate::sessions) message: Option<String>,
}

impl ProgramStatus {
    /// The agent the program's `app` names. A child record's names nothing, its agent being the
    /// hold's.
    pub(super) fn own_agent(&self) -> Option<&'static Agent> {
        if self.record_id.is_some() {
            return None;
        }
        agents::agent_reporting_status_as(self.app.as_deref()?)
    }

    /// As `debug log` shows it, its message left out as the user's own words.
    pub(in crate::sessions) fn log_line(&self) -> String {
        let state = match self.state {
            ProgramState::Idle => "idle",
            ProgramState::Working => "working",
            ProgramState::Done => "done",
            ProgramState::Blocked => "blocked",
            ProgramState::Failed => "failed",
            ProgramState::Clear => "clear",
        };
        let reason = self.blocked_reason.map_or("-", |reason| match reason {
            BlockedReason::Permission => "permission",
            BlockedReason::Question => "question",
            BlockedReason::Auth => "auth",
        });
        let id = self.record_id.as_deref().unwrap_or("-");
        let app = self.app.as_deref().unwrap_or("-");
        format!("{state} id={id} app={app} reason={reason}")
    }

    #[cfg(test)]
    pub(in crate::sessions) fn new(state: ProgramState) -> ProgramStatus {
        ProgramStatus {
            state,
            blocked_reason: None,
            record_id: None,
            app: None,
            message: None,
        }
    }
}
