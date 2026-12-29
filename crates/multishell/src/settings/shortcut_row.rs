//! What a Shortcuts row says of its command: the keys cell and the notes under it. Its page draws
//! them; docs/design/shortcuts.md has the rules.

use multishell_core::model::settings::{
    KeyCombination, ShortcutCommand, ShortcutOverride, ShortcutOverrides, ShortcutRefusal,
    UnavailableKeys,
};

use super::window::KeysEdit;

/// What the row's own column shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ShortcutKeysCell {
    Fixed,
    /// The keys typed, while the row asks whether to take them from their holder.
    Asking(KeyCombination),
    Recording,
    /// The user's keys, `None` for none.
    Changed(Option<KeyCombination>),
    FollowingDefault,
}

/// A line under the row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ShortcutNote {
    /// The question about keys another command holds.
    Taken {
        keys: KeyCombination,
        holder: ShortcutCommand,
    },
    Refusal(ShortcutRefusal),
    RecordingHint,
    /// Keys a pane gives up to the command.
    Warning(KeyCombination),
    /// The command whose change left this one no keys.
    DefaultTaken(ShortcutCommand),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ShortcutRow {
    pub(super) cell: ShortcutKeysCell,
    pub(super) notes: Vec<ShortcutNote>,
}

pub(super) fn shortcut_row(
    command: ShortcutCommand,
    edit: Option<&KeysEdit>,
    overrides: &ShortcutOverrides,
) -> ShortcutRow {
    let (is_recording, unavailable) = match edit {
        Some(KeysEdit::Recording { command: it, met }) if *it == command => (true, *met),
        _ => (false, None),
    };
    ShortcutRow {
        cell: keys_cell(command, is_recording, unavailable, overrides),
        notes: notes(command, is_recording, unavailable, overrides),
    }
}

fn keys_cell(
    command: ShortcutCommand,
    is_recording: bool,
    unavailable: Option<UnavailableKeys>,
    overrides: &ShortcutOverrides,
) -> ShortcutKeysCell {
    if command.is_fixed() {
        return ShortcutKeysCell::Fixed;
    }
    match unavailable {
        Some(UnavailableKeys::HeldBy { keys, .. }) => ShortcutKeysCell::Asking(keys),
        _ if is_recording => ShortcutKeysCell::Recording,
        _ if overrides.get(command).is_some() => ShortcutKeysCell::Changed(overrides.keys(command)),
        _ => ShortcutKeysCell::FollowingDefault,
    }
}

fn notes(
    command: ShortcutCommand,
    is_recording: bool,
    unavailable: Option<UnavailableKeys>,
    overrides: &ShortcutOverrides,
) -> Vec<ShortcutNote> {
    match unavailable {
        Some(UnavailableKeys::HeldBy { keys, holder }) => {
            vec![ShortcutNote::Taken { keys, holder }]
        }
        Some(UnavailableKeys::Refused(refusal)) => {
            vec![ShortcutNote::Refusal(refusal), ShortcutNote::RecordingHint]
        }
        None if is_recording => vec![ShortcutNote::RecordingHint],
        None => {
            let warning = match overrides.get(command) {
                Some(ShortcutOverride::Keys(keys))
                    if keys.is_taken_from_panes(overrides.platform()) =>
                {
                    Some(ShortcutNote::Warning(keys))
                }
                _ => None,
            };
            let default_taken = overrides
                .holder_of_default(command)
                .map(ShortcutNote::DefaultTaken);
            warning.into_iter().chain(default_taken).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use multishell_core::model::settings::{ShortcutKey, ShortcutModifiers, ShortcutPlatform};

    use super::super::shortcuts::tests::command_keys;
    use super::*;

    const ROW: ShortcutCommand = ShortcutCommand::SplitRight;
    const OTHER: ShortcutCommand = ShortcutCommand::NewTab;

    fn defaults() -> ShortcutOverrides {
        ShortcutOverrides::on(ShortcutPlatform::Mac)
    }

    fn changed(command: ShortcutCommand, change: ShortcutOverride) -> ShortcutOverrides {
        let mut overrides = defaults();
        overrides.set(Some(change), command);
        overrides
    }

    fn recording(met: Option<UnavailableKeys>) -> KeysEdit {
        KeysEdit::Recording { command: ROW, met }
    }

    fn held_by_other() -> UnavailableKeys {
        UnavailableKeys::HeldBy {
            keys: command_keys('t'),
            holder: OTHER,
        }
    }

    fn row(cell: ShortcutKeysCell, notes: &[ShortcutNote]) -> ShortcutRow {
        ShortcutRow {
            cell,
            notes: notes.to_vec(),
        }
    }

    #[test]
    fn a_command_with_no_change_follows_its_default_without_a_note() {
        assert_eq!(
            shortcut_row(ROW, None, &defaults()),
            row(ShortcutKeysCell::FollowingDefault, &[])
        );
    }

    #[test]
    fn a_fixed_command_says_so_without_a_note() {
        assert_eq!(
            shortcut_row(ShortcutCommand::Copy, None, &defaults()),
            row(ShortcutKeysCell::Fixed, &[])
        );
    }

    #[test]
    fn a_changed_command_shows_the_users_keys_or_that_it_has_none() {
        let keys = command_keys('k');
        assert_eq!(
            shortcut_row(ROW, None, &changed(ROW, ShortcutOverride::Keys(keys))),
            row(ShortcutKeysCell::Changed(Some(keys)), &[])
        );
        assert_eq!(
            shortcut_row(ROW, None, &changed(ROW, ShortcutOverride::NoKeys)),
            row(ShortcutKeysCell::Changed(None), &[])
        );
    }

    #[test]
    fn keys_a_pane_gives_up_are_warned_of_once_the_recording_ends() {
        let control_r =
            KeyCombination::new(ShortcutKey::Character('r'), ShortcutModifiers::CONTROL);
        let overrides = changed(ROW, ShortcutOverride::Keys(control_r));
        assert_eq!(
            shortcut_row(ROW, None, &overrides),
            row(
                ShortcutKeysCell::Changed(Some(control_r)),
                &[ShortcutNote::Warning(control_r)]
            )
        );
        assert_eq!(
            shortcut_row(ROW, Some(&recording(None)), &overrides),
            row(ShortcutKeysCell::Recording, &[ShortcutNote::RecordingHint])
        );
    }

    #[test]
    fn a_command_whose_default_another_took_names_that_command() {
        let default = defaults().default_keys(ROW).unwrap();
        let overrides = changed(OTHER, ShortcutOverride::Keys(default));
        assert_eq!(
            shortcut_row(ROW, None, &overrides),
            row(
                ShortcutKeysCell::FollowingDefault,
                &[ShortcutNote::DefaultTaken(OTHER)]
            )
        );
    }

    #[test]
    fn refused_keys_are_explained_above_the_hint_while_the_row_goes_on_recording() {
        let refusal = ShortcutRefusal::NeedsModifier;
        let edit = recording(Some(UnavailableKeys::Refused(refusal)));
        assert_eq!(
            shortcut_row(ROW, Some(&edit), &defaults()),
            row(
                ShortcutKeysCell::Recording,
                &[ShortcutNote::Refusal(refusal), ShortcutNote::RecordingHint]
            )
        );
    }

    #[test]
    fn keys_another_command_holds_are_shown_with_the_question_about_them_alone() {
        let edit = recording(Some(held_by_other()));
        assert_eq!(
            shortcut_row(ROW, Some(&edit), &defaults()),
            row(
                ShortcutKeysCell::Asking(command_keys('t')),
                &[ShortcutNote::Taken {
                    keys: command_keys('t'),
                    holder: OTHER
                }]
            )
        );
    }

    #[test]
    fn an_edit_of_anything_else_leaves_the_row_as_it_was() {
        let of_another_row = KeysEdit::Recording {
            command: OTHER,
            met: Some(held_by_other()),
        };
        for edit in [of_another_row, KeysEdit::AskingToRestore] {
            assert_eq!(
                shortcut_row(ROW, Some(&edit), &defaults()),
                row(ShortcutKeysCell::FollowingDefault, &[])
            );
        }
    }
}
