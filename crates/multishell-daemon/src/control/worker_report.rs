//! One worker's change, riding on a report. The daemon keeps the roster, a hook being a fresh
//! process with nothing to remember; see docs/design/agents/subagents.md.

use multishell_core::shared::command_word::CommandWord;
use multishell_core::shared::decoding::present_or_default;
use multishell_core::shared::text::truncated;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use strum::{IntoStaticStr, VariantArray};

use super::session_report::bounded_identifier;

/// Display only, so cut rather than dropped, as the message is.
const LONGEST_KIND: usize = 64;
const LONGEST_NAME: usize = 64;
const LONGEST_DESCRIPTION: usize = 200;

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, IntoStaticStr, VariantArray,
)]
#[strum(serialize_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum WorkerPhase {
    Started,
    /// A tool call inside it, the one sign a worker gives between its start
    /// and its end: how one whose start went unseen joins the roster.
    Working,
    Ended,
}

impl CommandWord for WorkerPhase {
    fn word(self) -> &'static str {
        self.into()
    }
}

/// Bounded as it is read, since any process may write a line. An id past the
/// report's limit counts as an unnamed worker's.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub struct WorkerReport {
    pub id: String,
    /// What the agent calls the kind: `Explore`, `Plan`, a custom agent's name.
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    pub(crate) phase: WorkerPhase,
    /// `false` on an end the agent takes no turn over, a cancelled worker's,
    /// so the last one out pays the Done; see agents/background-work.md.
    #[serde(
        rename = "wakes",
        default = "wakes_unless_said",
        deserialize_with = "present_or_wakes",
        skip_serializing_if = "bool::clone"
    )]
    pub wakes_agent: bool,
    /// Set on a shell a Stop lists by the agent's own id for it, not a pid.
    #[serde(
        rename = "shell",
        default,
        deserialize_with = "present_or_default",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub(crate) is_background_shell: bool,
    /// The worker that launched this one, absent for the agent's own.
    #[serde(rename = "parent", default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    /// The name the agent shows for this worker, where it gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) name: Option<String>,
    /// What the worker was launched to do, as the agent shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) description: Option<String>,
    /// Set on an end that was a kill or a failure, drawn as failed a while.
    #[serde(
        rename = "failed",
        default,
        deserialize_with = "present_or_default",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub(crate) has_failed: bool,
    /// Set on the worker's own stop while it is still listed, which a finished
    /// worker sends before it leaves and a killed one never.
    #[serde(
        rename = "paused",
        default,
        deserialize_with = "present_or_default",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub(crate) is_paused: bool,
}

impl WorkerReport {
    /// The id of a worker whose hook named none, whose id was too long, or
    /// that an older helper only counted.
    pub(crate) const ANONYMOUS_ID: &'static str = "";

    pub fn new(id: &str, phase: WorkerPhase) -> WorkerReport {
        WorkerReport {
            id: id_or_anonymous(id),
            kind: None,
            phase,
            wakes_agent: true,
            is_background_shell: false,
            parent_id: None,
            name: None,
            description: None,
            has_failed: false,
            is_paused: false,
        }
    }

    pub(crate) fn is_anonymous(&self) -> bool {
        self.id == Self::ANONYMOUS_ID
    }

    /// Each field kept within what a report may say.
    pub(super) fn bounded(mut self) -> WorkerReport {
        self.id = id_or_anonymous(self.id);
        self.kind = self.kind.map(|it| truncated(&it, LONGEST_KIND));
        self.parent_id = self.parent_id.and_then(bounded_identifier);
        self.name = self.name.map(|it| truncated(&it, LONGEST_NAME));
        self.description = self
            .description
            .map(|it| truncated(&it, LONGEST_DESCRIPTION));
        self
    }
}

fn id_or_anonymous(id: impl AsRef<str> + Into<String>) -> String {
    bounded_identifier(id).unwrap_or_else(|| WorkerReport::ANONYMOUS_ID.to_owned())
}

fn wakes_unless_said() -> bool {
    true
}

fn present_or_wakes<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(Option::<bool>::deserialize(deserializer)?.unwrap_or_else(wakes_unless_said))
}

impl Serialize for WorkerReport {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        WorkerReport::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for WorkerReport {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<WorkerReport, D::Error> {
        WorkerReport::deserialize(deserializer).map(WorkerReport::bounded)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::session_report::LONGEST_IDENTIFIER;
    use super::*;

    pub(crate) fn typed(id: &str, phase: WorkerPhase, kind: &str) -> WorkerReport {
        WorkerReport {
            kind: Some(kind.to_owned()),
            ..WorkerReport::new(id, phase)
        }
    }

    pub(crate) fn shell(id: &str, phase: WorkerPhase) -> WorkerReport {
        WorkerReport {
            is_background_shell: true,
            ..WorkerReport::new(id, phase)
        }
    }

    #[test]
    fn the_command_lines_phase_words_are_the_reports_own() {
        for &phase in WorkerPhase::VARIANTS {
            assert_eq!(serde_json::json!(phase), phase.word());
            assert_eq!(WorkerPhase::from_word(phase.word()), Some(phase));
        }
    }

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
        assert_eq!(bounded.kind.unwrap().chars().count(), LONGEST_KIND + 1);
        assert_eq!(bounded.name.unwrap().chars().count(), LONGEST_NAME + 1);
        assert_eq!(
            bounded.description.unwrap().chars().count(),
            LONGEST_DESCRIPTION + 1
        );
        assert_eq!(bounded.parent_id, None);
    }

    #[test]
    fn a_worker_keeps_an_id_up_to_the_longest_and_is_nobodys_past_it() {
        let longest = "é".repeat(LONGEST_IDENTIFIER);
        let too_long = format!("{longest}é");
        for (id, kept) in [
            (longest.as_str(), longest.as_str()),
            (&too_long, WorkerReport::ANONYMOUS_ID),
            ("", WorkerReport::ANONYMOUS_ID),
            (" a\n", " a\n"),
        ] {
            assert_eq!(WorkerReport::new(id, WorkerPhase::Started).id, kept);
            let line = serde_json::json!({ "id": id, "phase": "started" });
            let read: WorkerReport = serde_json::from_value(line).unwrap();
            assert_eq!(read.id, kept);
        }
    }

    #[test]
    fn a_null_reads_as_the_field_left_out() {
        for field in [
            "type",
            "wakes",
            "shell",
            "parent",
            "name",
            "description",
            "failed",
            "paused",
        ] {
            let line = serde_json::json!({ "id": "a", "phase": "ended", field: null });
            assert_eq!(
                serde_json::from_value::<WorkerReport>(line).ok(),
                Some(WorkerReport::new("a", WorkerPhase::Ended)),
                "{field}"
            );
        }
    }

    #[test]
    fn a_worker_read_off_the_channel_is_bounded_as_one_written_to_it() {
        let line = serde_json::json!({
            "id": "a".repeat(200), "phase": "ended", "type": "x".repeat(70), "wakes": false,
        });
        let worker: WorkerReport = serde_json::from_value(line).unwrap();
        assert!(worker.is_anonymous());
        assert_eq!(worker.phase, WorkerPhase::Ended);
        assert!(!worker.wakes_agent);
        assert!(worker.kind.unwrap().ends_with('…'));
    }
}
