//! `--worktree`, and the worktree a command acts on where none is named.

use multishell_daemon::control::{ControlRefusal, ControlRequest};
use serde_json::Value;
use uuid::Uuid;

use crate::Environment;
use crate::arguments::worktree_id;
use crate::command_options::CommandOptions;
use crate::control::{answer, refused};
use crate::reports::calling_pane;
use crate::usage_error::Failure;

/// The one named, else that of the pane a send goes to, else of the calling
/// pane; `None` is the one in view, for the app to choose.
pub(crate) fn worktree_option(
    options: &CommandOptions,
    sending_to: Option<Uuid>,
    topic: &'static str,
    environment: &Environment,
) -> Result<Option<String>, Failure> {
    if let Some(named) = options.get("worktree") {
        return Ok(Some(worktree_id(named, topic)?));
    }
    match sending_to {
        Some(pane) => worktree_of_pane(pane, environment),
        None => calling_worktree(environment),
    }
}

/// That of the pane this runs in, `None` outside one.
pub(crate) fn calling_worktree(environment: &Environment) -> Result<Option<String>, Failure> {
    match calling_pane(environment) {
        Some(pane) => worktree_of_pane(pane, environment),
        None => Ok(None),
    }
}

/// Asked of the app, as a tab may have moved since its shell started. `None`
/// where it holds no such pane: a debug helper may run in a release app's tab.
fn worktree_of_pane(id: Uuid, environment: &Environment) -> Result<Option<String>, Failure> {
    let answer = answer(&ControlRequest::DescribePane { id }, environment)?;
    match &answer.refusal {
        None => {}
        Some(ControlRefusal::NoPane { .. }) => return Ok(None),
        Some(refusal) => return Err(refused(refusal)),
    }
    let described: Option<Value> = answer
        .output
        .and_then(|text| serde_json::from_str(&text).ok());
    Ok(described
        .as_ref()
        .and_then(|pane| pane.get("worktree")?.as_str())
        .map(str::to_owned))
}
