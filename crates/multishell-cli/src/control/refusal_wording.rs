//! Each refusal in the words the helper exits with, as the Swift helper said them.

use multishell_daemon::control::ControlRefusal;
use multishell_daemon::control::wire_uuid::text;

pub(crate) fn wording(refusal: &ControlRefusal) -> String {
    match refusal {
        ControlRefusal::AgentWorking {} => {
            "an agent is working there; --force goes ahead anyway".to_owned()
        }
        ControlRefusal::InvalidValue { key, value } => format!("{key} takes no value \"{value}\""),
        ControlRefusal::NoAgent { id } => format!("no agent {id}; this build starts none yet"),
        ControlRefusal::NoAgentChosen {} => {
            "the project prefers no agent; name one with --agent".to_owned()
        }
        ControlRefusal::NoPane { id } => {
            format!("no pane {}; `multishell tabs list` names them", text(*id))
        }
        ControlRefusal::NoSetting { key } => format!(
            "no setting {key}; `multishell config global list` and \
             `multishell config project PROJECT_ID list` name the keys"
        ),
        ControlRefusal::NoTab { id } => {
            format!("no tab {}; `multishell tabs list` names them", text(*id))
        }
        ControlRefusal::NoWindow {} => "the main window is closed".to_owned(),
        ControlRefusal::NoWorktree { id } => {
            format!("no worktree {id}; `multishell worktrees list` names them")
        }
        ControlRefusal::ProjectNotAdded { path } => format!("{path} was not added as a project"),
        ControlRefusal::ReplyNotEncoded {} => "Multishell could not write its answer".to_owned(),
        ControlRefusal::ScreenshotFailed {} => {
            "nothing was drawn to capture; the window or pane is off screen".to_owned()
        }
        ControlRefusal::WindowInFullScreen {} => {
            "the main window is in full screen; `multishell window full-screen off` takes it out"
                .to_owned()
        }
        ControlRefusal::WindowMinimized {} => {
            "the main window is minimized; bring it back from the Dock".to_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    #[test]
    fn a_refusal_naming_a_tab_or_pane_spells_its_id_as_tabs_list_does() {
        let id = Uuid::from_u128(0xABCD);
        assert_eq!(
            wording(&ControlRefusal::NoTab { id }),
            "no tab 00000000-0000-0000-0000-00000000ABCD; `multishell tabs list` names them"
        );
        assert!(wording(&ControlRefusal::NoPane { id }).starts_with("no pane 00000000-"));
    }

    #[test]
    fn a_folder_refused_as_a_project_is_named_by_the_path_sent() {
        let refusal = ControlRefusal::ProjectNotAdded {
            path: "/tmp/notes".to_owned(),
        };
        assert_eq!(wording(&refusal), "/tmp/notes was not added as a project");
    }

    #[test]
    fn a_value_refused_is_quoted_and_a_setting_refused_says_where_keys_are_listed() {
        let invalid = ControlRefusal::InvalidValue {
            key: "themeID".to_owned(),
            value: "nope".to_owned(),
        };
        assert_eq!(wording(&invalid), "themeID takes no value \"nope\"");
        let no_setting = ControlRefusal::NoSetting {
            key: "bogus".to_owned(),
        };
        assert!(
            wording(&no_setting).starts_with("no setting bogus; `multishell config global list`")
        );
    }

    #[test]
    fn a_minimized_window_says_to_bring_it_back_from_the_dock() {
        assert_eq!(
            wording(&ControlRefusal::WindowMinimized {}),
            "the main window is minimized; bring it back from the Dock"
        );
    }

    #[test]
    fn an_empty_value_refused_still_shows_between_its_quotes() {
        let invalid = ControlRefusal::InvalidValue {
            key: "themeID".to_owned(),
            value: String::new(),
        };
        assert_eq!(wording(&invalid), "themeID takes no value \"\"");
    }
}
