//! Where a note's file goes: this machine's drops directory, or that of the
//! host the agent runs on, which its daemon writes.

use std::io;
use std::path::{Path, PathBuf};

use gpui::App;
use multishell_core::model::project::Host;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::system_words::system_sentence;
use multishell_daemon::drops_directory::{discard_note, write_note};
use multishell_daemon::{Client, ClientError};

use crate::app::log_error;
use crate::drops_directory::DropsDirectory;
use crate::hosts::Hosts;
use crate::workspace_state::saved_workspace;

pub(super) enum NotePlace {
    ThisMachine(PathBuf),
    Host(Client),
}

#[derive(Debug, thiserror::Error)]
pub(super) enum NoteError {
    #[error("this account has no home directory")]
    NoDropsDirectory,
    #[error("{}", system_sentence(.0))]
    ThisMachine(#[from] io::Error),
    #[error(transparent)]
    Host(#[from] ClientError),
}

impl NoteError {
    pub(super) fn is_host_away(&self) -> bool {
        matches!(self, NoteError::Host(ClientError::Disconnected))
    }
}

impl NotePlace {
    pub(super) fn of(worktree: &WorktreeId, cx: &App) -> Result<NotePlace, NoteError> {
        let host = saved_workspace(cx).and_then(|it| it.host_of(worktree));
        if let Some(Host::Remote(name)) = host {
            let client = Hosts::connected_client(Some(name), cx)?;
            return Ok(NotePlace::Host(client));
        }
        let drops = cx.try_global::<DropsDirectory>();
        let drops = drops.ok_or(NoteError::NoDropsDirectory)?;
        Ok(NotePlace::ThisMachine(drops.0.clone()))
    }

    pub(super) async fn write(&self, name: String, text: String) -> Result<PathBuf, NoteError> {
        Ok(match self {
            NotePlace::ThisMachine(drops) => write_note(drops, &name, &text)?,
            NotePlace::Host(client) => client.write_note(name, text).await?,
        })
    }

    /// A host's is left for its own sweep, a request that deletes a file being
    /// more than a few kilobytes are worth.
    pub(super) fn discard(&self, file: &Path) {
        if let NotePlace::ThisMachine(_) = self
            && let Err(error) = discard_note(file)
        {
            log_error("removing a note no agent was told of", &error);
        }
    }
}
