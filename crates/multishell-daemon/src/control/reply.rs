//! The app's answer to a request, one line on its connection, and why it
//! may refuse one. Data, not words: the helper says each refusal in English.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::wire_uuid;
use multishell_core::shared::json::socket_line;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlReply {
    /// For the helper to print; `None` for a request that prints nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refusal: Option<ControlRefusal>,
}

/// The refusals this build's requests give, spelled as Swift's enum was.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ControlRefusal {
    AgentWorking {},
    /// What an alert in the window would have said.
    Alert {
        title: String,
        message: String,
    },
    /// `None` where git could not count them.
    CommitsOnNoBranch {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        count: Option<i64>,
    },
    InvalidBranchName {
        #[serde(rename = "_0")]
        name: String,
    },
    InvalidValue {
        key: String,
        value: String,
    },
    /// This build starts no agents yet.
    NoAgent {
        id: String,
    },
    /// A prompt with no agent named, where no project prefers one.
    NoAgentChosen {},
    NoPane {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    NoProject {
        id: String,
    },
    NoProjectHolding {
        path: String,
    },
    NoSetting {
        key: String,
    },
    NoTab {
        #[serde(with = "wire_uuid")]
        id: Uuid,
    },
    /// The main window is closed, so there is nothing to size or draw.
    NoWindow {},
    NoWorktree {
        id: String,
    },
    /// Not in a repository git can read, or not there at all.
    ProjectNotAdded {
        path: String,
    },
    /// The pre-delete hook refused, in its words.
    RemovalVetoed {
        id: String,
        message: String,
    },
    /// The app did what was asked but could not write its answer down.
    ReplyNotEncoded {},
    /// Off screen, or not yet drawn, so there is nothing to capture.
    ScreenshotFailed {},
    /// Sized there, the window shrinks inside the full-screen space.
    WindowInFullScreen {},
    /// In the Dock: nothing draws it, and it takes no size.
    WindowMinimized {},
    WorktreeNotCreated {},
    WorktreeNotHideable {
        id: String,
    },
    /// Being created or removed, or showing a failed stage.
    WorktreeNotReady {
        id: String,
    },
    /// The project's own checkout.
    WorktreeNotRemovable {
        id: String,
    },
    WorktreeNotRemoved {
        id: String,
    },
}

impl ControlReply {
    pub fn done() -> ControlReply {
        ControlReply::default()
    }

    pub fn output(text: String) -> ControlReply {
        ControlReply {
            output: Some(text),
            refusal: None,
        }
    }

    pub fn refused(refusal: ControlRefusal) -> ControlReply {
        ControlReply {
            output: None,
            refusal: Some(refusal),
        }
    }

    /// `None` for a line that is not one reply, as from an app of another kind.
    pub fn parse(line: &str) -> Option<ControlReply> {
        serde_json::from_str(line).ok()
    }

    pub fn encoded_line(&self) -> String {
        socket_line(self).expect("a reply is plain data")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_is_written_as_the_swift_app_wrote_it() {
        let id = Uuid::from_u128(1);
        let replies = [
            (ControlReply::done(), "{}"),
            (
                ControlReply::output("{\n  \"a\" : 1\n}".to_owned()),
                r#"{"output":"{\n  \"a\" : 1\n}"}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::NoTab { id }),
                r#"{"refusal":{"noTab":{"id":"00000000-0000-0000-0000-000000000001"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::NoWindow {}),
                r#"{"refusal":{"noWindow":{}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::InvalidValue {
                    key: "themeID".to_owned(),
                    value: "x".to_owned(),
                }),
                r#"{"refusal":{"invalidValue":{"key":"themeID","value":"x"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::ProjectNotAdded {
                    path: "/tmp".to_owned(),
                }),
                r#"{"refusal":{"projectNotAdded":{"path":"/tmp"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::InvalidBranchName {
                    name: "a..b".to_owned(),
                }),
                r#"{"refusal":{"invalidBranchName":{"_0":"a..b"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::CommitsOnNoBranch {
                    id: "w-1".to_owned(),
                    count: None,
                }),
                r#"{"refusal":{"commitsOnNoBranch":{"id":"w-1"}}}"#,
            ),
            (
                ControlReply::refused(ControlRefusal::WorktreeNotCreated {}),
                r#"{"refusal":{"worktreeNotCreated":{}}}"#,
            ),
        ];
        for (reply, line) in replies {
            assert_eq!(reply.encoded_line(), format!("{line}\n"));
            assert_eq!(ControlReply::parse(line), Some(reply));
        }
    }

    #[test]
    fn an_empty_answer_or_a_refusal_this_build_does_not_know_is_no_reply() {
        assert_eq!(ControlReply::parse(""), None);
        assert_eq!(
            ControlReply::parse(r#"{"refusal":{"noGroups":{"id":"w-1"}}}"#),
            None
        );
    }
}
