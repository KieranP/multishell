use crate::control::{ReportedState, SessionStateReport};

/// The words that came with a state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::sessions) enum Message {
    Words(String),
    /// The agent waits on its own question, which the app words from its catalogue.
    AgentQuestion,
}

impl Message {
    /// As the banner and the card show it: a question is the app's to word.
    pub(super) fn shown_by(report: &SessionStateReport) -> Option<Message> {
        if report.asks_question == Some(true) {
            return Some(Message::AgentQuestion);
        }
        report.message.clone().map(Message::Words)
    }
}

/// What the last report about a key said beyond its state. It carries the
/// state it arrived with, so a note outlives no change that moves it.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::sessions) struct Note {
    pub(in crate::sessions) state: ReportedState,
    pub(in crate::sessions) message: Option<Message>,
    /// Seconds the finished command ran, where the source counted them.
    pub(in crate::sessions) duration: Option<f64>,
}

impl Note {
    pub(super) fn bare(state: ReportedState) -> Note {
        Note {
            state,
            message: None,
            duration: None,
        }
    }
}
