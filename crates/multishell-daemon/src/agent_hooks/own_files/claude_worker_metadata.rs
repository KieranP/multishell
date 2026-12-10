//! The file Claude keeps beside its transcript for each worker: which worker
//! launched it and what Claude calls it. No hook says either; see agents/background-work.md.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::control::LONGEST_IDENTIFIER;

/// Far more than the few hundred bytes Claude writes there.
const MOST_BYTES: u64 = 64 << 10;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ClaudeWorkerMetadata {
    /// The worker that launched this one, `None` for one the agent launched itself.
    pub(crate) parent_id: Option<String>,
    /// The name it was launched under, or the skill it runs as.
    pub(crate) name: Option<String>,
    pub(crate) description: Option<String>,
    /// Launched in the background, so Claude lists it until its run returns.
    pub(crate) is_background: bool,
}

impl ClaudeWorkerMetadata {
    /// `<project>/<session>.jsonl` keeps its workers in `<project>/<session>/subagents/`.
    fn path(worker_id: &str, transcript_path: &str) -> PathBuf {
        Path::new(transcript_path)
            .with_extension("")
            .join("subagents")
            .join(format!("agent-{worker_id}.meta.json"))
    }

    /// `None` where the file is missing or unreadable, as it is at the
    /// worker's start, which Claude announces before writing it.
    pub(crate) fn read(worker_id: &str, transcript_path: &str) -> Option<ClaudeWorkerMetadata> {
        if !is_safe_worker_id(worker_id) {
            return None;
        }
        let file = File::open(Self::path(worker_id, transcript_path)).ok()?;
        let mut data = Vec::new();
        file.take(MOST_BYTES).read_to_end(&mut data).ok()?;
        Self::parse(&data)
    }

    fn parse(data: &[u8]) -> Option<ClaudeWorkerMetadata> {
        let Value::Object(object) = serde_json::from_slice(data).ok()? else {
            return None;
        };
        let text = |key: &str| object.get(key).and_then(Value::as_str);
        let non_empty = |key: &str| text(key).filter(|it| !it.is_empty()).map(str::to_owned);
        Some(ClaudeWorkerMetadata {
            parent_id: text("parentAgentId")
                .filter(|id| is_safe_worker_id(id))
                .map(str::to_owned),
            name: non_empty("name"),
            description: non_empty("description"),
            is_background: text("requestShape") == Some("background"),
        })
    }
}

/// An id is put into a path, so one that could leave the folder is no worker's.
fn is_safe_worker_id(id: &str) -> bool {
    !id.is_empty()
        && id.chars().count() <= LONGEST_IDENTIFIER
        && id
            .chars()
            .all(|it| it.is_ascii_alphanumeric() || it == '-' || it == '_')
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    fn metadata(json: &str) -> Option<ClaudeWorkerMetadata> {
        ClaudeWorkerMetadata::parse(json.as_bytes())
    }

    #[test]
    fn a_worker_keeps_its_name_and_its_description_apart() {
        assert_eq!(
            metadata(
                r#"{"agentType":"general-purpose","description":"/code-review . high","name":"code-review"}"#
            ),
            Some(ClaudeWorkerMetadata {
                name: Some("code-review".to_owned()),
                description: Some("/code-review . high".to_owned()),
                ..ClaudeWorkerMetadata::default()
            })
        );
        assert_eq!(
            metadata(r#"{"description":"Reuse angle","parentAgentId":"ac15f9fedbcaa9669"}"#),
            Some(ClaudeWorkerMetadata {
                parent_id: Some("ac15f9fedbcaa9669".to_owned()),
                description: Some("Reuse angle".to_owned()),
                ..ClaudeWorkerMetadata::default()
            })
        );
    }

    #[test]
    fn a_parent_that_could_not_be_an_id_is_no_parent_and_a_file_that_is_not_json_is_no_metadata() {
        assert_eq!(
            metadata(r#"{"parentAgentId":"../x"}"#).unwrap().parent_id,
            None
        );
        assert_eq!(
            metadata(r#"{"name":"","description":""}"#),
            Some(ClaudeWorkerMetadata::default())
        );
        assert_eq!(metadata("not json"), None);
    }

    #[test]
    fn the_file_sits_in_the_sessions_folder_beside_its_transcript() {
        assert_eq!(
            ClaudeWorkerMetadata::path("a1", "/p/session.jsonl"),
            Path::new("/p/session/subagents/agent-a1.meta.json")
        );
    }

    #[test]
    fn a_worker_id_that_would_leave_the_folder_is_never_read() {
        let directory = scratch_dir("worker-metadata");
        std::fs::write(
            directory.path().join("x.meta.json"),
            r#"{"name":"planted"}"#,
        )
        .unwrap();
        std::fs::create_dir_all(directory.path().join("session/subagents/agent-")).unwrap();
        let transcript = directory.path().join("session.jsonl");
        assert_eq!(
            ClaudeWorkerMetadata::read("/../../../x", transcript.to_str().unwrap()),
            None
        );
    }
}
