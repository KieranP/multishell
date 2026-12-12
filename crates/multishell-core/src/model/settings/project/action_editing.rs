//! The Actions page's edits to the user's own actions, and the keys that
//! go with each name; Docs/design/actions.md.

use uuid::Uuid;

use super::ProjectSettings;
use crate::trimming::trimmed_of_all_whitespace_or_none;

impl ProjectSettings {
    /// The name stored, trimmed; `None` for a blank one or one another own
    /// action has, which changes nothing. The row's keys go with it.
    pub fn rename_action(&mut self, row: Uuid, name: &str) -> Option<String> {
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
        if old != name {
            // Keys under a name no action has were left by a dropped row.
            self.action_shortcuts.set(None, &name);
            self.action_shortcuts.rename(&old, &name);
        }
        Some(name)
    }

    /// Its keys go too, or a new action given its name would take them.
    pub fn remove_action(&mut self, row: Uuid) {
        let Some(index) = self.actions.iter().position(|it| it.row == row) else {
            return;
        };
        let removed = self.actions.remove(index);
        if removed.has_name() {
            self.action_shortcuts.set(None, &removed.name);
        }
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
            settings.rename_action(serve, "Start Server"),
            Some("Start Server".to_owned())
        );
        assert_eq!(
            settings.action_shortcuts.keys("Start Server"),
            Some(control_option('s'))
        );

        settings.remove_action(serve);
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

        assert_eq!(settings.rename_action(start, "St"), None);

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
    fn a_name_is_stored_trimmed_so_its_keys_survive_a_relaunch() {
        let mut settings = settings(&["Serve"]);
        settings
            .action_shortcuts
            .set(Some(control_option('s')), "Serve");

        let stored = settings.rename_action(row(&settings, 0), " Start Server ");

        assert_eq!(stored, Some("Start Server".to_owned()));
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

        assert_eq!(settings.rename_action(row(&settings, 0), "  "), None);

        assert_eq!(settings.actions[0].name, "Serve");
    }

    #[test]
    fn naming_a_row_never_inherits_keys_a_dropped_row_left_under_that_name() {
        let mut settings = settings(&[""]);
        settings
            .action_shortcuts
            .set(Some(control_option('s')), "Gone");

        settings.rename_action(row(&settings, 0), "Gone");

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

        settings.rename_action(row(&settings, 0), "Gone");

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

        settings.remove_action(row(&settings, 1));

        assert_eq!(
            settings.action_shortcuts.keys("Serve"),
            Some(control_option('s'))
        );
    }

    #[test]
    fn an_unknown_row_changes_nothing() {
        let mut settings = settings(&["Serve"]);
        let before = settings.clone();

        assert_eq!(settings.rename_action(Uuid::new_v4(), "Other"), None);
        settings.remove_action(Uuid::new_v4());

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
}
