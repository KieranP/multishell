//! A note for an agent: a file on its host, and a mention at its prompt which only the user's
//! Return sends. See docs/design/services/send-feedback.md.

pub(crate) mod choices;
pub(crate) mod handoff_state;
pub(crate) mod log_tail;
mod note_place;
pub(crate) mod note_text;
pub(crate) mod recipients;
pub(crate) mod send_claim;
pub(crate) mod send_foot;
pub(crate) mod send_items;
pub(crate) mod send_outcome;
pub(crate) mod worktree_choices;

#[cfg(test)]
pub(crate) mod tests;

use std::path::{Path, PathBuf};

use gpui::{App, AsyncApp, Context, Task, Window};
use multishell_core::integrations::agents::{FileMentions, agent, file_path_text};
use multishell_core::model::project::Host;
use multishell_core::model::worktree::WorktreeId;

use self::note_place::{NoteError, NotePlace};
use self::recipients::{HandoffRecipient, handoff_recipients};
use crate::dialogs::alert_words::{AlertWords, note_not_written};
use crate::dialogs::alerts::alert;
use crate::dialogs::ask_failure::host_away_alert;
use crate::hosts::host_of_worktree;
use crate::words::t;
use crate::workspace::{Workspace, worktree_in_view};
use crate::workspace_state::change;

pub(crate) struct Handoff {
    pub(crate) file_name: String,
    pub(crate) document: String,
    /// Put around the file's path for an agent whose prompt reads no mentions,
    /// a path alone telling it nothing.
    pub(crate) sentence: fn(&str) -> String,
}

/// Why nothing reached the agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum HandoffFailure {
    /// The pane took no paste: it closed, its agent left, its shell has not
    /// started or its host is away.
    NotPasted,
    /// Why the file could not be written, for whoever sent it to say.
    NotWritten(AlertWords),
}

/// A note for an agent whose tab is not open yet, its first task naming it.
pub(crate) struct WrittenNote {
    place: NotePlace,
    file: PathBuf,
    /// The file as that agent's prompt names one.
    pub(crate) mention: String,
}

impl WrittenNote {
    pub(crate) async fn write(
        worktree: &WorktreeId,
        agent_id: &str,
        file_name: String,
        document: String,
        cx: &mut AsyncApp,
    ) -> Result<WrittenNote, AlertWords> {
        let place = cx.update(|cx| NotePlace::of(worktree, cx));
        let place = place.map_err(|error| note_failure(&error, worktree, cx))?;
        let file = place.write(file_name, document).await;
        let file = file.map_err(|error| note_failure(&error, worktree, cx))?;
        Ok(WrittenNote {
            mention: mention(&file, agent_id, str::to_owned)
                .unwrap_or_else(|| file.display().to_string()),
            place,
            file,
        })
    }

    /// For a tab that did not open.
    pub(crate) fn discard(&self) {
        self.place.discard(&self.file);
    }
}

pub(crate) fn not_pasted_words(agent_name: &str) -> String {
    t!("handoff-not-pasted", agent = agent_name)
}

/// For a page's Send, which says the rest over its foot.
pub(crate) fn alert_if_not_written(
    failure: impl Future<Output = Option<HandoffFailure>> + 'static,
    cx: &mut App,
) {
    cx.spawn(async move |cx| {
        if let Some(HandoffFailure::NotWritten(words)) = failure.await {
            cx.update(|cx| alert(&words, cx));
        }
    })
    .detach();
}

impl Workspace {
    /// Whether the same agent is still there to send to.
    pub(crate) fn can_hand_to(&self, recipient: &HandoffRecipient, cx: &App) -> bool {
        handoff_recipients(&recipient.worktree, self.panes().read(cx), cx)
            .iter()
            .any(|it| it.recipient == *recipient)
    }

    /// Writes the note where the agent can read it, then pastes its mention.
    pub(crate) fn hand_over(
        &mut self,
        handoff: Handoff,
        recipient: HandoffRecipient,
        takes_keyboard: bool,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Task<Result<(), HandoffFailure>> {
        match NotePlace::of(&recipient.worktree, cx) {
            Ok(place) => self.hand_over_at(place, handoff, recipient, takes_keyboard, window, cx),
            Err(error) => Task::ready(Err(not_written(&error))),
        }
    }

    fn hand_over_at(
        &mut self,
        place: NotePlace,
        handoff: Handoff,
        recipient: HandoffRecipient,
        takes_keyboard: bool,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Task<Result<(), HandoffFailure>> {
        let pane = self.panes().read(cx).pane(recipient.pane);
        if !pane.is_some_and(|pane| pane.read(cx).takes_input()) {
            return Task::ready(Err(HandoffFailure::NotPasted));
        }
        cx.spawn_in(window, async move |workspace, cx| {
            let Handoff {
                file_name,
                document,
                sentence,
            } = handoff;
            let file = match place.write(file_name, document).await {
                Ok(file) => file,
                Err(error) => return Err(not_written(&error)),
            };
            let is_pasted = workspace.update_in(cx, |workspace, window, cx| {
                workspace.paste_mention(&file, sentence, &recipient, takes_keyboard, window, cx)
            });
            if is_pasted.unwrap_or(false) {
                return Ok(());
            }
            place.discard(&file);
            Err(HandoffFailure::NotPasted)
        })
    }

    /// `false` where the agent left while the file was written: a shell in its
    /// place would be typed the sentence.
    fn paste_mention(
        &mut self,
        file: &Path,
        sentence: fn(&str) -> String,
        recipient: &HandoffRecipient,
        takes_keyboard: bool,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> bool {
        if !self.can_hand_to(recipient, cx) {
            return false;
        }
        let Some(pane) = self.panes().read(cx).pane(recipient.pane).cloned() else {
            return false;
        };
        let Some(text) = mention(file, &recipient.agent_id, sentence) else {
            return false;
        };
        // The space after it leaves the prompt ready for the next word.
        let is_pasted = pane.update(cx, |pane, cx| pane.paste_unasked(&(text + " "), cx));
        if is_pasted && takes_keyboard {
            change(cx, |store| store.focus_session(recipient.pane));
            if worktree_in_view(cx) == Some(&recipient.worktree) {
                self.return_keyboard(window, cx);
            }
        }
        is_pasted
    }
}

fn note_failure(error: &NoteError, worktree: &WorktreeId, cx: &mut AsyncApp) -> AlertWords {
    if !error.is_host_away() {
        return note_not_written(error);
    }
    cx.update(|cx| {
        let host = host_of_worktree(worktree, cx).and_then(Host::to_host_name);
        host_away_alert(host.as_deref(), cx)
    })
}

/// A host away is no alert: the page says of its pane that it took no paste.
fn not_written(error: &NoteError) -> HandoffFailure {
    if error.is_host_away() {
        return HandoffFailure::NotPasted;
    }
    HandoffFailure::NotWritten(note_not_written(error))
}

/// By its whole path: the drops directory is outside every worktree.
fn mention(file: &Path, agent_id: &str, sentence: fn(&str) -> String) -> Option<String> {
    let mentions = agent(agent_id)
        .and_then(|agent| agent.file_mention_prefix)
        .map(|prefix| FileMentions {
            prefix,
            relative_to: None,
        });
    let path = file_path_text(&[file.to_path_buf()], mentions.as_ref())?;
    Some(match mentions {
        Some(_) => path,
        None => sentence(&path),
    })
}
