use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use strum::VariantArray;

/// A state a banner can be asked for. Never running: a banner per tool call is noise.
#[derive(Clone, Copy, Debug, PartialEq, Eq, VariantArray)]
pub enum NotifiableState {
    Attention,
    Failed,
    Done,
}

impl NotifiableState {
    /// In the order the settings page lists them, most urgent first.
    pub const ALL: &[Self] = Self::VARIANTS;

    /// The preference's key for it in the state file.
    pub fn word(self) -> &'static str {
        match self {
            Self::Attention => "attention",
            Self::Failed => "error",
            Self::Done => "done",
        }
    }
}

/// Which reported states notify for a tab nobody is looking at; off until asked, where the
/// permission prompt belongs.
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
    pub fn notifies(&self, state: NotifiableState) -> bool {
        match state {
            NotifiableState::Attention => self.on_attention,
            NotifiableState::Failed => self.on_failure,
            NotifiableState::Done => self.on_done,
        }
    }

    pub fn set(&mut self, state: NotifiableState, notifies: bool) {
        match state {
            NotifiableState::Attention => self.on_attention = notifies,
            NotifiableState::Failed => self.on_failure = notifies,
            NotifiableState::Done => self.on_done = notifies,
        }
    }
}

/// Also reads the three-way picker these toggles replaced, an unknown word as off. Each
/// toggle reads on its own, so a bad value in a hand-edited file costs that toggle alone.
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
                let is_on = |state: NotifiableState| {
                    let toggle = toggles.get(state.word());
                    toggle.and_then(Value::as_bool).unwrap_or(false)
                };
                Ok(NotificationPreference {
                    on_attention: is_on(NotifiableState::Attention),
                    on_failure: is_on(NotifiableState::Failed),
                    on_done: is_on(NotifiableState::Done),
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

    fn only(state: NotifiableState) -> NotificationPreference {
        let mut preference = NotificationPreference::default();
        preference.set(state, true);
        preference
    }

    #[test]
    fn each_notified_state_is_asked_for_on_its_own() {
        for &state in NotifiableState::ALL {
            let one = only(state);
            assert!(one.notifies(state), "{state:?}");
            for &other in NotifiableState::ALL {
                if other != state {
                    assert!(!one.notifies(other), "{state:?} turns on {other:?}");
                }
            }
        }
        assert!(
            NotifiableState::ALL
                .iter()
                .all(|it| !NotificationPreference::default().notifies(*it))
        );
    }

    #[test]
    fn a_state_this_build_has_not_got_is_not_one_and_a_bad_value_costs_its_own_toggle() {
        assert_eq!(
            read(r#"{ "done": true, "whisper": true, "error": "yes" }"#),
            only(NotifiableState::Done)
        );
    }

    #[test]
    fn a_word_from_before_the_toggles_keeps_what_the_picker_said() {
        assert_eq!(read(r#""attentionOnly""#), only(NotifiableState::Attention));
        let everything = read(r#""attentionAndDone""#);
        assert!(
            NotifiableState::ALL
                .iter()
                .all(|it| everything.notifies(*it)),
            "the picker's last rung was all three"
        );
        assert_eq!(read(r#""off""#), NotificationPreference::default());
        assert_eq!(read(r#""whisper""#), NotificationPreference::default());
    }

    #[test]
    fn the_toggles_are_written_under_the_words_reports_use() {
        let preference = only(NotifiableState::Failed);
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
    fn a_states_word_is_the_key_its_toggle_is_written_under() {
        for &state in NotifiableState::ALL {
            let written = serde_json::to_value(only(state)).unwrap();
            assert_eq!(written[state.word()], true, "{state:?}");
        }
    }

    #[test]
    fn a_value_neither_a_word_nor_toggles_fails_for_the_workspace_to_tolerate() {
        assert!(serde_json::from_str::<NotificationPreference>("3").is_err());
    }
}
