use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::shared::session_state::SessionState;

/// Which reported states post a notification for a tab nobody is looking at.
/// Off until asked for, which is also where the permission prompt belongs.
/// Never running or idle: a banner per tool call would be noise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize)]
pub struct NotificationPreference {
    #[serde(rename = "attention")]
    on_attention: bool,
    #[serde(rename = "error")]
    on_failure: bool,
    #[serde(rename = "done")]
    on_done: bool,
}

impl NotificationPreference {
    /// The states a banner can be asked for, in the order the settings page
    /// lists them, most urgent first.
    pub const NOTIFIABLE_STATES: [SessionState; 3] = [
        SessionState::Attention,
        SessionState::Failed,
        SessionState::Done,
    ];

    /// Whether a state raises a banner. Every state answers, so a caller can
    /// hand this whatever was reported.
    pub fn notifies(&self, state: SessionState) -> bool {
        match state {
            SessionState::Attention => self.on_attention,
            SessionState::Failed => self.on_failure,
            SessionState::Done => self.on_done,
            SessionState::Running | SessionState::Idle => false,
        }
    }

    /// Running and idle never notify, so setting either changes nothing.
    pub fn set(&mut self, state: SessionState, notifies: bool) {
        match state {
            SessionState::Attention => self.on_attention = notifies,
            SessionState::Failed => self.on_failure = notifies,
            SessionState::Done => self.on_done = notifies,
            SessionState::Running | SessionState::Idle => {}
        }
    }
}

/// Also reads the three-way picker these toggles replaced, by its word; one
/// this build does not know reads as off. Each toggle is read on its own,
/// so one bad value in a hand-edited file costs that toggle alone.
impl<'de> Deserialize<'de> for NotificationPreference {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let all = NotificationPreference {
            on_attention: true,
            on_failure: true,
            on_done: true,
        };
        match Value::deserialize(deserializer)? {
            Value::String(word) => Ok(match word.as_str() {
                "attentionOnly" => NotificationPreference {
                    on_attention: true,
                    ..NotificationPreference::default()
                },
                "attentionAndDone" => all,
                _ => NotificationPreference::default(),
            }),
            Value::Object(toggles) => {
                let toggle = |key: &str| toggles.get(key).and_then(Value::as_bool).unwrap_or(false);
                Ok(NotificationPreference {
                    on_attention: toggle("attention"),
                    on_failure: toggle("error"),
                    on_done: toggle("done"),
                })
            }
            _ => Err(D::Error::custom(
                "a notification preference is an object of toggles",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(json: &str) -> NotificationPreference {
        serde_json::from_str(json).unwrap()
    }

    fn only(state: SessionState) -> NotificationPreference {
        let mut preference = NotificationPreference::default();
        preference.set(state, true);
        preference
    }

    #[test]
    fn each_notified_state_is_asked_for_on_its_own_and_running_never_banners() {
        let mut all = NotificationPreference::default();
        for state in SessionState::ALL {
            all.set(state, true);
        }
        assert!(!all.notifies(SessionState::Running));
        assert!(!all.notifies(SessionState::Idle));

        for state in NotificationPreference::NOTIFIABLE_STATES {
            let one = only(state);
            assert!(one.notifies(state), "{state:?}");
            for other in NotificationPreference::NOTIFIABLE_STATES {
                if other != state {
                    assert!(!one.notifies(other), "{state:?} turns on {other:?}");
                }
            }
        }
        assert!(
            NotificationPreference::NOTIFIABLE_STATES
                .iter()
                .all(|it| !NotificationPreference::default().notifies(*it))
        );
    }

    #[test]
    fn a_state_this_build_has_not_got_is_not_one_and_a_bad_value_costs_its_own_toggle() {
        assert_eq!(
            read(r#"{ "done": true, "whisper": true, "error": "yes" }"#),
            only(SessionState::Done)
        );
    }

    #[test]
    fn a_word_from_before_the_toggles_keeps_what_the_picker_said() {
        assert_eq!(read(r#""attentionOnly""#), only(SessionState::Attention));
        let everything = read(r#""attentionAndDone""#);
        assert!(
            NotificationPreference::NOTIFIABLE_STATES
                .iter()
                .all(|it| everything.notifies(*it)),
            "the picker's last rung was all three"
        );
        assert_eq!(read(r#""off""#), NotificationPreference::default());
        assert_eq!(read(r#""whisper""#), NotificationPreference::default());
    }

    #[test]
    fn the_toggles_are_written_under_the_words_reports_use() {
        let mut preference = only(SessionState::Failed);
        preference.set(SessionState::Running, true);
        assert_eq!(
            serde_json::to_value(preference).unwrap(),
            serde_json::json!({ "attention": false, "error": true, "done": false })
        );
        assert_eq!(
            read(&serde_json::to_string(&preference).unwrap()),
            preference
        );
    }

    #[test]
    fn a_value_neither_a_word_nor_toggles_fails_for_the_workspace_to_tolerate() {
        assert!(serde_json::from_str::<NotificationPreference>("3").is_err());
    }
}
