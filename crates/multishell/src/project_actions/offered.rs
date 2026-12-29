//! Which actions a project offers: the user's own, then its file's once
//! trusted, then the names of those that wait for the user's yes.

use multishell_core::model::project::Project;
use multishell_core::model::settings::{
    KeyCombination, ProjectAction, ProjectSettings, SharedProjectSettings,
};

/// The user's own with a name and a command, then the file's once trusted.
/// With no file the settings keep a row the Actions page has not filled in.
pub(super) fn actions_in_force(
    settings: &ProjectSettings,
    file: Option<&SharedProjectSettings>,
) -> impl Iterator<Item = ProjectAction> {
    let layered = settings.layered(file).actions;
    layered.into_iter().filter(ProjectAction::is_filled_in)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OfferedAction {
    pub(crate) name: String,
    pub(crate) keys: Option<KeyCombination>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct OfferedActions {
    /// The user's own, then the file's; neither group is empty.
    pub(crate) in_force: Vec<Vec<OfferedAction>>,
    /// Shown by name alone, as nothing of theirs may run.
    pub(crate) untrusted: Vec<String>,
}

impl OfferedActions {
    pub(super) fn of(project: &Project, file: Option<&SharedProjectSettings>) -> OfferedActions {
        let settings = &project.settings;
        let is_own = |name: &str| {
            let mut own = settings.actions.iter();
            own.any(|it| it.name == name && it.is_filled_in())
        };
        let offered = |action: ProjectAction| OfferedAction {
            keys: settings.action_shortcuts.keys(&action.name),
            name: action.name,
        };
        let (own, from_file): (Vec<_>, Vec<_>) = actions_in_force(settings, file)
            .map(offered)
            .partition(|it| is_own(&it.name));
        let untrusted = file
            .filter(|file| !settings.trusts_shared_settings(file))
            .and_then(|file| file.actions.as_ref())
            .into_iter()
            .flatten()
            .map(|it| it.name.clone())
            .filter(|name| !is_own(name))
            .collect();
        OfferedActions {
            in_force: [own, from_file]
                .into_iter()
                .filter(|group| !group.is_empty())
                .collect(),
            untrusted,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use multishell_core::shared::hex_digest::sha256_hex;

    use super::*;

    const FILE: &str = r#"{ "actions": [
        { "name": "Serve", "command": "npm run dev" },
        { "name": "Migrate", "command": "bin/migrate" }] }"#;

    fn file() -> SharedProjectSettings {
        SharedProjectSettings::from_file_bytes(FILE.as_bytes()).unwrap()
    }

    fn project_with(actions: &[(&str, &str)]) -> Project {
        let mut project = Project::new(Path::new("/repos/demo"));
        project.settings.actions = actions
            .iter()
            .map(|(name, command)| ProjectAction::new(*name, *command))
            .collect();
        project
    }

    fn names(offered: &OfferedActions) -> Vec<Vec<&str>> {
        offered
            .in_force
            .iter()
            .map(|group| group.iter().map(|it| it.name.as_str()).collect())
            .collect()
    }

    #[test]
    fn an_untrusted_files_actions_are_named_and_not_in_force() {
        let project = project_with(&[("Test", "make test")]);
        let offered = OfferedActions::of(&project, Some(&file()));
        assert_eq!(names(&offered), [["Test"]]);
        assert_eq!(offered.untrusted, ["Serve", "Migrate"]);
    }

    #[test]
    fn a_trusted_files_actions_follow_the_users_own_in_a_group_of_theirs() {
        let mut project = project_with(&[("Test", "make test")]);
        let digest = sha256_hex(FILE.as_bytes());
        project.settings.record_trust_decision(&digest, true);
        let keys = KeyCombination::from_spelling("ctrl+alt+m").unwrap();
        project.settings.action_shortcuts.set(Some(keys), "Migrate");

        let offered = OfferedActions::of(&project, Some(&file()));

        assert_eq!(names(&offered), [vec!["Test"], vec!["Serve", "Migrate"]]);
        assert_eq!(offered.in_force[1][1].keys, Some(keys));
        assert!(offered.untrusted.is_empty());
    }

    #[test]
    fn an_own_action_stands_in_for_the_files_of_its_name_once_it_has_a_command() {
        let filled_in = OfferedActions::of(&project_with(&[("Serve", "bin/dev")]), Some(&file()));
        assert_eq!(names(&filled_in), [["Serve"]]);
        assert_eq!(filled_in.untrusted, ["Migrate"]);

        let blank = OfferedActions::of(&project_with(&[("Serve", " ")]), Some(&file()));
        assert!(blank.in_force.is_empty());
        assert_eq!(blank.untrusted, ["Serve", "Migrate"]);

        let alone = OfferedActions::of(&project_with(&[("Serve", " ")]), None);
        assert_eq!(alone, OfferedActions::default());
    }
}
