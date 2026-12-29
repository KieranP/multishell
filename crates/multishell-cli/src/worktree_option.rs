//! `--worktree`, and the worktree a command acts on where none is named.

use multishell_daemon::control::{ControlRefusal, ControlRequest, WorktreeControlId};
use uuid::Uuid;

use crate::Environment;
use crate::arguments::worktree_id;
use crate::command_options::CommandOptions;
use crate::control::{described_pane, refused, reply};
use crate::outcome::Failure;
use crate::reports::calling_pane;

/// The one named, else that of the pane a send goes to, else of the calling
/// pane; `None` is the one in view, for the app to choose.
pub(crate) fn worktree_option(
    options: &CommandOptions,
    sending_to: Option<Uuid>,
    environment: &Environment,
) -> Result<Option<WorktreeControlId>, Failure> {
    if let Some(named) = options.get("worktree") {
        return Ok(Some(worktree_id(named)?));
    }
    match sending_to {
        Some(pane) => worktree_of_pane(pane, environment),
        None => calling_worktree(environment),
    }
}

/// That of the pane this runs in, `None` outside one.
pub(crate) fn calling_worktree(
    environment: &Environment,
) -> Result<Option<WorktreeControlId>, Failure> {
    match calling_pane(environment) {
        Some(pane) => worktree_of_pane(pane, environment),
        None => Ok(None),
    }
}

/// Asked of the app, as a tab may have moved since its shell started. `None`
/// where it holds no such pane: a debug helper may run in a release app's tab.
fn worktree_of_pane(
    id: Uuid,
    environment: &Environment,
) -> Result<Option<WorktreeControlId>, Failure> {
    let reply = reply(&ControlRequest::DescribePane { id }, environment)?;
    match &reply.refusal {
        None => Ok(Some(described_pane(reply.output.as_deref())?.worktree)),
        Some(ControlRefusal::NoPane { .. }) => Ok(None),
        Some(refusal) => Err(refused(refusal)),
    }
}
