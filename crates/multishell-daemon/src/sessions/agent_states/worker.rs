//! One worker an agent has out, as the reports about it tell it; see
//! docs/design/agents/subagents.md and background-work.md.

use multishell_core::shared::continuous_instant::ContinuousInstant;
use uuid::Uuid;

use crate::control::WorkerReport;
use crate::protocol::WorkerSummary;

const SHELL_PREFIX: &str = "shell:";
/// The place every worker started past the roster limit shares.
pub(super) const OVERFLOW_ID: &str = "overflow:";
/// Given to workers reported without an id, so an unnamed end takes one of
/// those before a named one.
pub(super) const ANONYMOUS_PREFIX: &str = "anonymous:";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Worker {
    pub(super) id: String,
    /// What the agent calls the kind, `None` where no report said.
    pub(super) kind: Option<String>,
    pub(super) name: Option<String>,
    pub(super) description: Option<String>,
    /// The worker that launched it, `None` for the agent's own or where no
    /// report has said yet.
    pub(super) parent_id: Option<String>,
    /// Handed in by `stamp_changes`, never read from a clock.
    pub(super) started_at: Option<ContinuousInstant>,
    /// How many workers share this place; above one only for the overflow place
    /// and where an agent starts two workers under one id.
    pub(super) occurrences: u32,
    /// Set on a shell the agent backgrounded, whose exit is its end.
    pub(super) pid: Option<i32>,
    /// A shell a launch or a Stop named by the agent's own id, which the next
    /// Stop's list ends by leaving it out.
    pub(super) is_listed_shell: bool,
    /// Put on by a list before its start landed, so that start is this
    /// worker's own rather than a second one under its id.
    pub(super) awaits_start: bool,
    /// On the roster when a Stop was held for it: background work, not one an
    /// interrupt could have killed without a word.
    pub(super) was_out_at_stop: bool,
    /// Reported since the last held Stop; a Stop that finds it silent does not
    /// vouch for it, its end may have been lost.
    pub(super) was_heard_since_stop: bool,
    /// Ended, and kept while a worker it launched is out.
    pub(super) has_ended: bool,
    /// Killed or failed, drawn so until swept.
    pub(super) has_failed: bool,
    /// Handed in by `stamp_changes`, never read from a clock.
    pub(super) failed_at: Option<ContinuousInstant>,
    /// Named by an agent's list of background work, which a later list ends
    /// by leaving it out.
    pub(super) was_listed: bool,
    /// An agent, not a shell, launched in the background by a tool call whose
    /// result named it; only Claude's hooks report one.
    pub(super) is_background_agent: bool,
    /// A launched worker leaving the list without its own stop was killed.
    pub(super) last_report_was_its_stop: bool,
    /// Paused, and the last of its own work has just ended, which wakes it, so
    /// it is kept until the next list.
    pub(super) awaits_resume: bool,
}

impl Worker {
    pub(super) fn new(id: &str, kind: Option<String>) -> Worker {
        Worker {
            id: id.to_owned(),
            kind,
            name: None,
            description: None,
            parent_id: None,
            started_at: None,
            occurrences: 1,
            pid: None,
            is_listed_shell: false,
            awaits_start: false,
            was_out_at_stop: false,
            was_heard_since_stop: true,
            has_ended: false,
            has_failed: false,
            failed_at: None,
            was_listed: false,
            is_background_agent: false,
            last_report_was_its_stop: false,
            awaits_resume: false,
        }
    }

    pub(super) fn shell(pid: i32) -> Worker {
        Worker {
            pid: Some(pid),
            ..Worker::new(&format!("{SHELL_PREFIX}{pid}"), None)
        }
    }

    /// `id` in place of the report's, for one an unnamed start was given.
    pub(super) fn from_report(report: &WorkerReport, id: &str) -> Worker {
        Worker {
            name: report.name.clone(),
            description: report.description.clone(),
            parent_id: report.parent_id.clone(),
            ..Worker::new(id, report.kind.clone())
        }
    }

    pub(super) fn anonymous_id() -> String {
        format!("{ANONYMOUS_PREFIX}{}", Uuid::new_v4())
    }

    pub(super) fn is_background_shell(&self) -> bool {
        self.pid.is_some() || self.is_listed_shell
    }

    pub(super) fn is_anonymous(&self) -> bool {
        self.id.starts_with(ANONYMOUS_PREFIX)
    }

    /// What a later report adds; a field it leaves out stays.
    pub(super) fn adopt_details(&mut self, report: &WorkerReport) {
        if let Some(parent_id) = &report.parent_id {
            self.parent_id = Some(parent_id.clone());
        }
        if let Some(name) = &report.name {
            self.name = Some(name.clone());
        }
        if let Some(description) = &report.description {
            self.description = Some(description.clone());
        }
    }

    /// Named by a launch or a list before any start of its own. A background
    /// shell sends none, so only other work waits for one.
    pub(super) fn mark_named_before_start(&mut self, is_background_shell: bool) {
        self.is_listed_shell = is_background_shell;
        self.awaits_start = !is_background_shell;
    }

    /// Drawn failed until swept, its stamp left for `stamp_changes` and its
    /// starts counted as one.
    pub(super) fn mark_failed(&mut self) {
        self.has_failed = true;
        self.failed_at = None;
        self.occurrences = 1;
    }

    pub(super) fn summary(&self, now: ContinuousInstant) -> WorkerSummary {
        WorkerSummary {
            id: self.id.clone(),
            kind: self.kind.clone(),
            name: self.name.clone(),
            description: self.description.clone(),
            parent: self.parent_id.clone(),
            age: self
                .started_at
                .map(|started| now.saturating_duration_since(started)),
            occurrences: self.occurrences,
            is_shell: self.is_background_shell(),
            has_failed: self.has_failed,
        }
    }
}
