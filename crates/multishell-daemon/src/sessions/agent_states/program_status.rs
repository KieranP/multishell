//! One report a program in a terminal made about itself through OSC 7501.
//! See Docs/design/agents/program-status.md.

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
