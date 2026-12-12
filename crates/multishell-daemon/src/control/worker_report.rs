//! One worker's change, riding on a report. The daemon keeps the roster, a
//! hook being a fresh process with nothing to remember; see
//! Docs/design/agents/subagents.md.

use serde::{Deserialize, Deserializer, Serialize};

use super::session_report::{LONGEST_IDENTIFIER, bounded_identifier, truncated};

/// Display only, so cut rather than dropped, as the message is.
const LONGEST_TYPE: usize = 64;
const LONGEST_NAME: usize = 64;
const LONGEST_DESCRIPTION: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkerPhase {
    Started,
    /// A tool call inside it, the one sign a worker gives between its start
    /// and its end: how one whose start went unseen joins the roster.
    Working,
    Ended,
}

/// Every string is bounded both ways through `new`, since any process may
/// write a line. An id past the report's limit counts as an unnamed worker's.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct WorkerReport {
    pub id: String,
    /// What the agent calls the kind: `Explore`, `Plan`, a custom agent's name.
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    pub phase: WorkerPhase,
    /// `false` on an end the agent takes no turn over, a cancelled worker's,
    /// so the last one out pays the Done; see agents/background-work.md.
    #[serde(rename = "wakes", skip_serializing_if = "Option::is_none")]
    pub wakes_agent: Option<bool>,
    /// Set on a shell a Stop lists by the agent's own id for it, not a pid.
    #[serde(rename = "shell", skip_serializing_if = "Option::is_none")]
    pub is_background_shell: Option<bool>,
    /// The worker that launched this one, absent for the agent's own.
    #[serde(rename = "parent", skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    /// The name the agent shows for this worker, where it gave one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// What the worker was launched to do, as the agent shows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Set on an end that was a kill or a failure, drawn as failed a while.
    #[serde(rename = "failed", skip_serializing_if = "Option::is_none")]
    pub has_failed: Option<bool>,
    /// Set on the worker's own stop while it is still listed, which a finished
    /// worker sends before it leaves and a killed one never.
    #[serde(rename = "paused", skip_serializing_if = "Option::is_none")]
    pub is_paused: Option<bool>,
}

impl WorkerReport {
    /// The id of a worker whose hook named none, whose id was too long, or
    /// that an older helper only counted.
    pub const ANONYMOUS_ID: &'static str = "";

    pub fn new(id: &str, phase: WorkerPhase) -> WorkerReport {
        WorkerReport {
            id: if id.chars().count() <= LONGEST_IDENTIFIER {
                id.to_owned()
            } else {
                Self::ANONYMOUS_ID.to_owned()
            },
            kind: None,
            phase,
            wakes_agent: None,
            is_background_shell: None,
            parent_id: None,
            name: None,
            description: None,
            has_failed: None,
            is_paused: None,
        }
    }

    pub fn is_anonymous(&self) -> bool {
        self.id == Self::ANONYMOUS_ID
    }

    /// Each field kept within what a report may say.
    pub fn bounded(mut self) -> WorkerReport {
        if self.id.chars().count() > LONGEST_IDENTIFIER {
            Self::ANONYMOUS_ID.clone_into(&mut self.id);
        }
        self.kind = self.kind.map(|it| truncated(&it, LONGEST_TYPE));
        self.parent_id = self.parent_id.and_then(bounded_identifier);
        self.name = self.name.map(|it| truncated(&it, LONGEST_NAME));
        self.description = self
            .description
            .map(|it| truncated(&it, LONGEST_DESCRIPTION));
        self
    }
}

/// The fields as written, bounded once read.
#[derive(Deserialize)]
struct WrittenWorker {
    id: String,
    #[serde(rename = "type", default)]
    kind: Option<String>,
    phase: WorkerPhase,
    #[serde(rename = "wakes", default)]
    wakes_agent: Option<bool>,
    #[serde(rename = "shell", default)]
    is_background_shell: Option<bool>,
    #[serde(rename = "parent", default)]
    parent_id: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(rename = "failed", default)]
    has_failed: Option<bool>,
    #[serde(rename = "paused", default)]
    is_paused: Option<bool>,
}

impl<'de> Deserialize<'de> for WorkerReport {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<WorkerReport, D::Error> {
        let written = WrittenWorker::deserialize(deserializer)?;
        Ok(WorkerReport {
            id: written.id,
            kind: written.kind,
            phase: written.phase,
            wakes_agent: written.wakes_agent,
            is_background_shell: written.is_background_shell,
            parent_id: written.parent_id,
            name: written.name,
            description: written.description,
            has_failed: written.has_failed,
            is_paused: written.is_paused,
        }
        .bounded())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_workers_type_name_and_description_are_cut_and_a_long_id_is_nobodys() {
        let mut worker =
            WorkerReport::new(&"i".repeat(LONGEST_IDENTIFIER + 1), WorkerPhase::Started);
        worker.kind = Some("t".repeat(100));
        worker.name = Some("n".repeat(100));
        worker.description = Some("d".repeat(300));
        worker.parent_id = Some("p".repeat(LONGEST_IDENTIFIER + 1));
        let bounded = worker.bounded();
        assert!(bounded.is_anonymous());
        assert_eq!(bounded.kind.unwrap().chars().count(), LONGEST_TYPE + 1);
        assert_eq!(bounded.name.unwrap().chars().count(), LONGEST_NAME + 1);
        assert_eq!(
            bounded.description.unwrap().chars().count(),
            LONGEST_DESCRIPTION + 1
        );
        assert_eq!(bounded.parent_id, None);
    }

    #[test]
    fn a_worker_read_off_the_channel_is_bounded_as_one_written_to_it() {
        let line = serde_json::json!({
            "id": "a".repeat(200), "phase": "ended", "type": "x".repeat(70), "wakes": false,
        });
        let worker: WorkerReport = serde_json::from_value(line).unwrap();
        assert!(worker.is_anonymous());
        assert_eq!(worker.phase, WorkerPhase::Ended);
        assert_eq!(worker.wakes_agent, Some(false));
        assert!(worker.kind.unwrap().ends_with('…'));
    }
}
