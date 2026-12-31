//! The built `multishell` run to its end over a stand-in app. Tests holding a
//! shell or a pipe are programs of their own, or a run started here would inherit it.
#![allow(
    clippy::expect_used,
    clippy::let_underscore_must_use,
    clippy::panic,
    clippy::unwrap_used,
    reason = "a panic is how a test fails"
)]

mod ci;
mod control;
mod panes;
mod pr;
mod review;
mod sends;
#[path = "../support/mod.rs"]
mod support;
mod usage;

use multishell_daemon::control::{ControlReply, ControlRequest, wire_uuid};
use support::{CONTROL_SOCKET, Listener, Run, run};
use uuid::Uuid;

const WORKTREE: &str = "w-89abcdef";

/// What `line`, run in `pane`, asked of an app that gives `replies` in turn.
fn asked_from(
    pane: Option<Uuid>,
    line: &[&str],
    replies: Vec<ControlReply>,
) -> (Run, Vec<ControlRequest>) {
    let app = Listener::answering(replies);
    let socket = app.path_text();
    let pane = pane.map(wire_uuid::text);
    let mut environment = vec![(CONTROL_SOCKET, socket.as_str())];
    environment.extend(pane.as_deref().map(|pane| ("MULTISHELL_PANE_ID", pane)));
    let output = run(line, &environment);
    (output, app.requests_up_to_a_barrier())
}

/// What a send answers.
fn receipt() -> ControlReply {
    ControlReply::output(r#"{"itemCount":2}"#.to_owned())
}

/// What `panes show` answers of a pane in `worktree`.
fn described_in(worktree: &str) -> ControlReply {
    ControlReply::output(format!(r#"{{"worktree":"{worktree}"}}"#))
}
