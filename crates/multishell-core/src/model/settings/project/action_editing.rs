//! The Actions page's edits to the user's own actions, and the keys that
//! go with each name; docs/design/actions.md.

use uuid::Uuid;

use super::ProjectSettings;
use crate::model::settings::SharedProjectSettings;
use crate::trimming::trimmed_of_all_whitespace_or_none;

/// What the repository's file says of actions, as keys are held by name and an
/// own action and the file's can share one.
#[derive(Clone, Copy, Debug)]
pub enum FileActions<'a> {
    /// Not read yet, or it would not read: any name may be one of its.
    Unknown,
    Known(Option<&'a SharedProjectSettings>),
}

impl FileActions<'_> {
    fn may_have(self, name: &str) -> bool {
        match self {
            FileActions::Unknown => true,
            FileActions::Known(file) => file
                .and_then(|it| it.actions.as_ref())
                .is_some_and(|actions| actions.iter().any(|it| it.name == name)),
        }
    }
}

/// What an edit does to the open tabs of a name, which go where its keys do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionTabChange {
    /// No action has the name any more, or the next given it takes them over.
    LetGo(String),
    Renamed {
        from: String,
        to: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenamedAction {
    /// As stored, trimmed.
    pub name: String,
    pub tab_changes: Vec<ActionTabChange>,
}

impl ProjectSettings {
    /// `None`, nothing changed, for a blank name or another own action's. The row's keys and tabs
    /// go with it, unless a trusted file's action runs or might run by them.
    pub fn rename_action(
        &mut self,
        row: Uuid,
        name: &str,
        file: FileActions,
    ) -> Option<RenamedAction> {
        let name = trimmed_of_all_whitespace_or_none(name)?.to_owned();
        let is_taken = self
            .actions
            .iter()
            .any(|it| it.row != row && it.name == name);
        if is_taken {
            return None;
        }
        let action = self.actions.iter_mut().find(|it| it.row == row)?;
        let old = std::mem::replace(&mut action.name, name.clone());
        let mut tab_changes = Vec::new();
        if old != name {
            // Keys and tabs under a name no action has were left by a dropped row.
            if !file.may_have(&name) {
                self.action_shortcuts.set(None, &name);
                tab_changes.push(ActionTabChange::LetGo(name.clone()));
            }
            let stays_with_file = match file {
                FileActions::Known(Some(shared)) => {
                    self.trusts_shared_settings(shared) && file.may_have(&old)
                }
                FileActions::Known(None) => false,
                FileActions::Unknown => true,
            };
            if !stays_with_file {
                self.action_shortcuts.rename(&old, &name);
                tab_changes.push(ActionTabChange::Renamed {
                    from: old,
                    to: name.clone(),
                });
            }
        }
        Some(RenamedAction { name, tab_changes })
    }

    /// Its keys go too, or a new action given its name would take them; they
    /// stay where the file's action of that name is left to hold them.
    pub fn remove_action(&mut self, row: Uuid, file: FileActions) -> Vec<ActionTabChange> {
        let Some(index) = self.actions.iter().position(|it| it.row == row) else {
            return Vec::new();
        };
        let removed = self.actions.remove(index);
        if removed.has_name() && !file.may_have(&removed.name) {
            self.action_shortcuts.set(None, &removed.name);
            return vec![ActionTabChange::LetGo(removed.name)];
        }
        Vec::new()
    }

    /// The page's order is the play menu's and, on export, the file's. A
    /// destination past the end leaves the order as it was.
    pub fn move_action(&mut self, row: Uuid, destination: usize) {
        let Some(source) = self.actions.iter().position(|it| it.row == row) else {
            return;
        };
        if source == destination || destination >= self.actions.len() {
            return;
        }
        let moved = self.actions.remove(source);
        self.actions.insert(destination, moved);
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::shortcuts::{KeyCombination, ShortcutKey, ShortcutModifiers};
    use super::super::ProjectAction;
    use super::*;

    const NO_FILE: FileActions<'static> = FileActions::Known(None);

    fn control_option(character: char) -> KeyCombination {
        KeyCombination::new(
            ShortcutKey::Character(character),
            ShortcutModifiers::CONTROL.with_option(),
        )
    }

    fn settings(names: &[&str]) -> ProjectSettings {
        ProjectSettings {
            actions: names
                .iter()
                .map(|name| ProjectAction::new(*name, "true"))
                .collect(),
            ..ProjectSettings::default()
        }
    }

    fn row(settings: &ProjectSettings, index: usize) -> Uuid {
        settings.actions[index].row
    }

    #[test]
    fn a_renamed_action_keeps_its_keys_and_a_removed_one_frees_them() {
        let mut settings = settings(&["Serve"]);
        settings
            .action_shortcuts
            .set(Some(control_option('s')), "Serve");
        let serve = row(&settings, 0);

        assert_eq!(
            settings.rename_action(serve, "Start Server", NO_FILE),
            Some(RenamedAction {
                name: "Start Server".to_owned(),
                tab_changes: vec![
                    ActionTabChange::LetGo("Start Server".to_owned()),
                    ActionTabChange::Renamed {
                        from: "Serve".to_owned(),
                        to: "Start Server".to_owned(),
                    },
                ],
            })
        );
        assert_eq!(
            settings.action_shortcuts.keys("Start Server"),
            Some(control_option('s'))
        );

        assert_eq!(
            settings.remove_action(serve, NO_FILE),
            [ActionTabChange::LetGo("Start Server".to_owned())]
        );
        assert!(settings.actions.is_empty());
        assert!(settings.action_shortcuts.is_empty());
    }

    #[test]
    fn a_name_another_own_action_has_is_refused_and_both_keep_their_keys() {
        let mut settings = settings(&["St", "Start"]);
        settings
            .action_shortcuts
            .set(Some(control_option('t')), "St");
        settings
            .action_shortcuts
            .set(Some(control_option('s')), "Start");
        let start = row(&settings, 1);

        assert_eq!(settings.rename_action(start, "St", NO_FILE), None);

        let names: Vec<&str> = settings.actions.iter().map(|it| it.name.as_str()).collect();
        assert_eq!(names, ["St", "Start"]);
        assert_eq!(
            settings.action_shortcuts.keys("St"),
            Some(control_option('t'))
        );
        assert_eq!(
            settings.action_shortcuts.keys("Start"),
            Some(control_option('s'))
        );
    }

    #[test]
    fn a_rename_away_from_an_untrusted_files_name_takes_the_keys_and_tabs_and_one_to_itself_none() {
        let file = file_with_serve();
        let mut settings = settings(&["Serve"]);
        settings
            .action_shortcuts
            .set(Some(control_option('s')), "Serve");
        let serve = row(&settings, 0);

        let kept = settings.rename_action(serve, "Serve", FileActions::Known(Some(&file)));
        assert_eq!(kept.unwrap().tab_changes, []);

        let renamed = settings.rename_action(serve, "Start", FileActions::Known(Some(&file)));
        assert!(
            renamed
                .unwrap()
                .tab_changes
                .contains(&ActionTabChange::Renamed {
                    from: "Serve".to_owned(),
                    to: "Start".to_owned(),
                })
        );
        assert_eq!(settings.action_shortcuts.keys("Serve"), None);
        assert_eq!(
            settings.action_shortcuts.keys("Start"),
            Some(control_option('s'))
        );
    }

    #[test]
    fn a_name_is_stored_trimmed_so_its_keys_survive_a_relaunch() {
        let mut settings = settings(&["Serve"]);
        settings
            .action_shortcuts
            .set(Some(control_option('s')), "Serve");

        let stored = settings.rename_action(row(&settings, 0), " Start Server ", NO_FILE);

        assert_eq!(stored.unwrap().name, "Start Server");
        let reloaded: ProjectSettings =
            serde_json::from_value(serde_json::to_value(&settings).unwrap()).unwrap();
        assert_eq!(reloaded.actions[0].name, "Start Server");
        assert_eq!(
            reloaded.action_shortcuts.keys("Start Server"),
            Some(control_option('s'))
        );
    }

    #[test]
    fn a_blank_name_is_refused_and_the_row_keeps_its_own() {
        let mut settings = settings(&["Serve"]);

        assert_eq!(
            settings.rename_action(row(&settings, 0), "  ", NO_FILE),
            None
        );

        assert_eq!(settings.actions[0].name, "Serve");
    }

    #[test]
    fn naming_a_row_never_inherits_keys_a_dropped_row_left_under_that_name() {
        let mut settings = settings(&[""]);
        settings
            .action_shortcuts
            .set(Some(control_option('s')), "Gone");

        settings.rename_action(row(&settings, 0), "Gone", NO_FILE);

        assert_eq!(settings.action_shortcuts.keys("Gone"), None);
    }

    #[test]
    fn renaming_onto_a_name_only_left_over_keys_hold_keeps_the_actions_own_keys() {
        let mut settings = settings(&["Deploy"]);
        settings
            .action_shortcuts
            .set(Some(control_option('s')), "Gone");
        settings
            .action_shortcuts
            .set(Some(control_option('d')), "Deploy");

        settings.rename_action(row(&settings, 0), "Gone", NO_FILE);

        assert_eq!(
            settings.action_shortcuts.keys("Gone"),
            Some(control_option('d'))
        );
    }

    #[test]
    fn removing_a_blank_row_leaves_every_named_actions_keys() {
        let mut settings = settings(&["Serve", ""]);
        settings
            .action_shortcuts
            .set(Some(control_option('s')), "Serve");

        settings.remove_action(row(&settings, 1), NO_FILE);

        assert_eq!(
            settings.action_shortcuts.keys("Serve"),
            Some(control_option('s'))
        );
    }

    #[test]
    fn an_unknown_row_changes_nothing() {
        let mut settings = settings(&["Serve"]);
        let before = settings.clone();

        assert_eq!(
            settings.rename_action(Uuid::new_v4(), "Other", NO_FILE),
            None
        );
        settings.remove_action(Uuid::new_v4(), NO_FILE);

        assert_eq!(settings, before);
    }

    #[test]
    fn a_moved_row_lands_at_the_given_place_and_keeps_its_identity() {
        let mut settings = settings(&["Serve", "Migrate", "Seed"]);
        let serve = row(&settings, 0);

        settings.move_action(serve, 2);

        let names: Vec<&str> = settings.actions.iter().map(|it| it.name.as_str()).collect();
        assert_eq!(names, ["Migrate", "Seed", "Serve"]);
        assert_eq!(row(&settings, 2), serve);
    }

    #[test]
    fn a_move_past_the_end_onto_itself_or_of_an_unknown_row_changes_nothing() {
        let mut settings = settings(&["Serve", "Migrate"]);
        let before = settings.clone();

        settings.move_action(row(&settings, 0), 2);
        settings.move_action(row(&settings, 1), 1);
        settings.move_action(Uuid::new_v4(), 0);

        assert_eq!(settings, before);
    }

    fn file_with_serve() -> SharedProjectSettings {
        let json = br#"{ "actions": [{ "name": "Serve", "command": "bin/dev" }] }"#;
        SharedProjectSettings::from_file_bytes(json).unwrap()
    }

    #[test]
    fn a_trusted_files_action_keeps_the_keys_an_own_one_of_its_name_is_renamed_or_removed_from() {
        let file = file_with_serve();
        let known = FileActions::Known(Some(&file));
        let keys = Some(control_option('s'));
        let mut trusting = settings(&["Serve"]);
        trusting.action_shortcuts.set(keys, "Serve");
        trusting.record_trust_decision(file.digest().unwrap(), true);
        let mut removing = trusting.clone();

        let renamed = trusting.rename_action(row(&trusting, 0), "Start", known);
        let let_go = removing.remove_action(row(&removing, 0), known);

        assert_eq!(
            renamed.unwrap().tab_changes,
            [ActionTabChange::LetGo("Start".to_owned())]
        );
        assert_eq!(let_go, []);

        assert_eq!(trusting.action_shortcuts.keys("Serve"), keys);
        assert_eq!(trusting.action_shortcuts.keys("Start"), None);
        assert_eq!(removing.action_shortcuts.keys("Serve"), keys);
    }

    #[test]
    fn keys_a_file_not_yet_read_might_hold_are_neither_cleared_nor_moved() {
        let keys = Some(control_option('s'));
        let mut settings = settings(&["Start"]);
        settings.action_shortcuts.set(keys, "Serve");

        let renamed = settings.rename_action(row(&settings, 0), "Serve", FileActions::Unknown);
        assert_eq!(renamed.unwrap().tab_changes, []);
        assert_eq!(settings.action_shortcuts.keys("Serve"), keys);
        settings.rename_action(row(&settings, 0), "Start", FileActions::Unknown);
        assert_eq!(settings.action_shortcuts.keys("Start"), None);
        let let_go = settings.remove_action(row(&settings, 0), FileActions::Unknown);
        assert_eq!(let_go, []);

        assert_eq!(settings.action_shortcuts.keys("Serve"), keys);
    }
}
