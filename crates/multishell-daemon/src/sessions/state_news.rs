//! What a session's or a worktree's dot tells the app: its detail, and the news of its moves.

use multishell_core::shared::continuous_instant::ContinuousInstant;

use super::agent_states::{AgentState, Message, Note, shown};
use crate::control::SessionStateReport;
use crate::protocol::{StateDetail, StateNews};

/// A report naming this daemon's own pid names none: an older helper's walk
/// ends at the app, this process when local. See agents/reports-and-hooks.md.
pub(super) fn reported_pid(report: &SessionStateReport) -> Option<i32> {
    let own = i32::try_from(std::process::id()).ok();
    report.pid.filter(|pid| Some(*pid) != own)
}

/// What a session's or worktree's dot says beyond its state, aged at `now`.
pub(super) fn state_detail(state: &AgentState, now: ContinuousInstant) -> StateDetail {
    let (message, asks_question) =
        words_or_question(state.standing_note().and_then(|note| note.message.clone()));
    StateDetail {
        age: state
            .since()
            .map(|since| now.saturating_duration_since(since)),
        message,
        asks_question,
        workers: state.worker_summaries(now),
    }
}

/// A move worth telling the user of; nothing for one to no dot.
pub(super) fn news_of(note: Note, is_silent: bool) -> Option<StateNews> {
    let state = shown(note.state)?;
    let (message, asks_question) = words_or_question(note.message);
    Some(StateNews {
        state,
        message,
        duration: note.duration,
        is_silent,
        asks_question,
    })
}

pub(super) fn news_of_processes_gone(
    state: &mut AgentState,
    gone: &[i32],
    is_seen: bool,
    now: ContinuousInstant,
) -> Vec<StateNews> {
    let notes = state.note_processes_gone(gone, is_seen, now).into_iter();
    notes.filter_map(|note| news_of(note, false)).collect()
}

/// A question is the app's to word, so it travels as a flag.
fn words_or_question(message: Option<Message>) -> (Option<String>, bool) {
    match message {
        Some(Message::Words(words)) => (Some(words), false),
        Some(Message::AgentQuestion) => (None, true),
        None => (None, false),
    }
}
