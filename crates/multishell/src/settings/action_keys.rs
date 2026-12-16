//! The Actions page's Keys column: an action's keys recorded in place as a
//! Shortcuts row records a command's, judged by the same rules but never
//! taken from a menu command; Docs/design/actions.md.

use gpui::{AnyElement, App, Context, Hsla, Keystroke, SharedString, div, prelude::*, px};
use multishell_core::model::project::ProjectId;
use multishell_core::model::settings::{
    KeyCombination, ProjectAction, ShortcutCommand, ShortcutOverrides, ShortcutPlatform,
    ShortcutRefusal,
};
use uuid::Uuid;

use super::colors::SettingsColors;
use super::controls::{keys_face, override_start_button, tight_symbol_button};
use super::form::SMALL_TEXT_SIZE;
use super::shortcuts::{
    RecorderInput, command_title, recorder_input, recorder_text, refusal_text, warning_text,
};
use super::window::{SettingsView, write_store};
use crate::components::tooltip::WithTooltip;
use crate::icons::Icon;
use crate::menus::shortcuts_in_force;
use crate::shared_settings::settings_in_file;
use crate::words::t;
use crate::workspace_state::saved_workspace;

const KEYS_CELL_SPACING: f32 = 6.0;
const NOTE_SPACING: f32 = 4.0;

/// Why keys typed on an action row were not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActionKeysRefusal {
    Refused(ShortcutRefusal),
    /// A menu command holds them, and the menu would fire first.
    HeldBy {
        keys: KeyCombination,
        holder: ShortcutCommand,
    },
}

/// The line under an action's keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActionKeysNote {
    Refusal(ActionKeysRefusal),
    /// Keys a pane gives up to the action.
    Warning(KeyCombination),
}

/// The action row taking keys. By its row, as its name is only written on
/// Return; the keys go to whatever name it has when they are typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ActionKeysRecording {
    pub(crate) project: ProjectId,
    pub(crate) row: Uuid,
    pub(crate) refusal: Option<ActionKeysRefusal>,
}

/// What a key typed on a recording action row does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActionKeysAnswer {
    Cancel,
    /// The action's keys from now on, `None` for none; the recording ends.
    Store(Option<KeyCombination>),
    /// The recording goes on, saying why.
    Refuse(ActionKeysRefusal),
}

/// Keys a menu command holds are refused rather than taken: an action holds
/// no default to fall back on, and the menu fires first.
pub(crate) fn judge_for_action(
    overrides: &ShortcutOverrides,
    keys: KeyCombination,
) -> Result<(), ActionKeysRefusal> {
    if let Some(refusal) = keys.refusal(overrides.platform()) {
        return Err(ActionKeysRefusal::Refused(refusal));
    }
    match overrides.command_holding(keys) {
        Some(holder) if holder.is_fixed() => {
            Err(ActionKeysRefusal::Refused(ShortcutRefusal::HeldByFixed {
                keys,
                holder,
            }))
        }
        Some(holder) => Err(ActionKeysRefusal::HeldBy { keys, holder }),
        None => Ok(()),
    }
}

pub(crate) fn answer(input: RecorderInput, overrides: &ShortcutOverrides) -> ActionKeysAnswer {
    match input {
        RecorderInput::Cancel => ActionKeysAnswer::Cancel,
        RecorderInput::Clear => ActionKeysAnswer::Store(None),
        RecorderInput::Keys(keys) => match judge_for_action(overrides, keys) {
            Ok(()) => ActionKeysAnswer::Store(Some(keys)),
            Err(refusal) => ActionKeysAnswer::Refuse(refusal),
        },
    }
}

/// While its row records, why the last keys were refused; after, the pane's
/// warning, or the menu command since given the keys, which fires instead.
pub(crate) fn note(
    recording: Option<&ActionKeysRecording>,
    keys: Option<KeyCombination>,
    overrides: &ShortcutOverrides,
) -> Option<ActionKeysNote> {
    if let Some(recording) = recording {
        return recording.refusal.map(ActionKeysNote::Refusal);
    }
    let keys = keys?;
    match judge_for_action(overrides, keys) {
        Ok(()) => keys
            .is_taken_from_panes(overrides.platform())
            .then_some(ActionKeysNote::Warning(keys)),
        Err(refusal) => Some(ActionKeysNote::Refusal(refusal)),
    }
}

fn note_line(
    note: ActionKeysNote,
    platform: ShortcutPlatform,
    colors: SettingsColors,
) -> Option<(String, Hsla)> {
    match note {
        ActionKeysNote::Refusal(ActionKeysRefusal::Refused(refusal)) => {
            Some((refusal_text(refusal, platform), colors.destructive))
        }
        ActionKeysNote::Refusal(ActionKeysRefusal::HeldBy { keys, holder }) => Some((
            t!(
                "actions-keys-held",
                keys = keys.label(platform),
                command = command_title(holder)
            ),
            colors.destructive,
        )),
        ActionKeysNote::Warning(keys) => {
            warning_text(keys, platform).map(|text| (text, colors.warning))
        }
    }
}

/// The name the recording row has now, an own row or one of the file's;
/// `None` once it is gone or blank, which ends the recording.
fn recorded_name(recording: &ActionKeysRecording, cx: &App) -> Option<String> {
    let own = &saved_workspace(cx)?
        .project(&recording.project)?
        .settings
        .actions;
    let in_file = settings_in_file(&recording.project, cx)
        .and_then(|it| it.actions.as_deref())
        .unwrap_or_default()
        .iter()
        .filter(|action| holds_its_own_keys(action, own));
    own.iter()
        .chain(in_file)
        .find(|it| it.row == recording.row)
        .filter(|it| it.has_name())
        .map(|it| it.name.clone())
}

/// Keys are held by name, so an own action of a file's action's name has them.
pub(super) fn holds_its_own_keys(in_file: &ProjectAction, own: &[ProjectAction]) -> bool {
    !own.iter().any(|it| it.name == in_file.name)
}

fn store_keys(project: &ProjectId, name: &str, keys: Option<KeyCombination>, cx: &mut App) {
    let Some(mut settings) = saved_workspace(cx)
        .and_then(|it| it.project(project))
        .map(|it| it.settings.clone())
    else {
        return;
    };
    settings.action_shortcuts.set(keys, name);
    write_store(|store| store.set_project_settings(project, settings), cx);
}

/// Records keys on the action row in place of the window's own bindings,
/// the menus included, while a row records.
pub(super) fn intercept(
    view: &mut SettingsView,
    keystroke: &Keystroke,
    cx: &mut Context<SettingsView>,
) -> bool {
    let Some(recording) = view.recording_action.clone() else {
        return false;
    };
    let Some(name) = recorded_name(&recording, cx) else {
        view.recording_action = None;
        cx.notify();
        return false;
    };
    let Some(input) = recorder_input(keystroke) else {
        return false;
    };
    let overrides = shortcuts_in_force(cx);
    view.recording_action = match answer(input, &overrides) {
        ActionKeysAnswer::Cancel => None,
        ActionKeysAnswer::Store(keys) => {
            store_keys(&recording.project, &name, keys, cx);
            None
        }
        ActionKeysAnswer::Refuse(refusal) => Some(ActionKeysRecording {
            refusal: Some(refusal),
            ..recording
        }),
    };
    cx.notify();
    true
}

/// A named action's keys: the recorder while its row records, else its keys
/// or the button that starts recording them, and the note under them.
pub(super) fn keys_cell(
    view: &SettingsView,
    project: &ProjectId,
    action: &ProjectAction,
    keys: Option<KeyCombination>,
    colors: SettingsColors,
    cx: &Context<SettingsView>,
) -> AnyElement {
    let overrides = shortcuts_in_force(cx);
    let platform = overrides.platform();
    let row = action.row;
    let recording = view
        .recording_action
        .as_ref()
        .filter(|it| it.project == *project && it.row == row);
    let id = SharedString::from(format!("action-keys-{row}"));
    let help = t!("actions-keys-help", name = action.name.clone());
    let start = {
        let project = project.clone();
        cx.listener(move |view, _, _, cx| view.start_recording_action(project.clone(), row, cx))
    };
    let controls: Vec<AnyElement> = if recording.is_some() {
        vec![
            keys_face(
                id,
                recorder_text(view.held_modifiers, platform),
                true,
                colors,
            )
            .into_any_element(),
        ]
    } else if let Some(keys) = keys {
        let cleared = project.clone();
        let name = action.name.clone();
        vec![
            keys_face(id, keys.label(platform), false, colors)
                .cursor_pointer()
                .with_tooltip(help)
                .on_click(start)
                .into_any_element(),
            tight_symbol_button(
                SharedString::from(format!("action-keys-clear-{row}")),
                Icon::XCircle,
                t!("actions-keys-clear-help", name = action.name.clone()),
                colors,
            )
            .on_click(move |_, _, cx| store_keys(&cleared, &name, None, cx))
            .into_any_element(),
        ]
    } else {
        vec![
            override_start_button(id, help, colors)
                .on_click(start)
                .into_any_element(),
        ]
    };
    let note = note(recording, keys, &overrides).and_then(|it| note_line(it, platform, colors));
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(NOTE_SPACING))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(KEYS_CELL_SPACING))
                .children(controls),
        )
        .children(note.map(|(text, color)| {
            div()
                .text_size(px(SMALL_TEXT_SIZE))
                .text_color(color)
                .child(text)
        }))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use multishell_core::model::settings::{ShortcutKey, ShortcutModifiers, ShortcutOverride};

    use super::*;

    fn control_option_s() -> KeyCombination {
        KeyCombination::new(
            ShortcutKey::Character('s'),
            ShortcutModifiers::CONTROL.with_option(),
        )
    }

    fn command_and(character: char) -> KeyCombination {
        KeyCombination::new(
            ShortcutKey::Character(character),
            ShortcutModifiers::COMMAND,
        )
    }

    fn recording(refusal: Option<ActionKeysRefusal>) -> ActionKeysRecording {
        ActionKeysRecording {
            project: ProjectId::from("/repos/demo"),
            row: Uuid::new_v4(),
            refusal,
        }
    }

    #[test]
    fn keys_free_of_every_rule_are_stored_and_end_the_recording() {
        assert_eq!(
            answer(
                RecorderInput::Keys(control_option_s()),
                &ShortcutOverrides::on(ShortcutPlatform::Mac)
            ),
            ActionKeysAnswer::Store(Some(control_option_s()))
        );
    }

    #[test]
    fn keys_a_menu_command_holds_are_refused_naming_it_never_taken_from_it() {
        assert_eq!(
            answer(
                RecorderInput::Keys(command_and('t')),
                &ShortcutOverrides::on(ShortcutPlatform::Mac)
            ),
            ActionKeysAnswer::Refuse(ActionKeysRefusal::HeldBy {
                keys: command_and('t'),
                holder: ShortcutCommand::NewTab
            })
        );
    }

    #[test]
    fn a_fixed_commands_keys_and_keys_the_core_refuses_are_refused_with_their_reason() {
        let overrides = ShortcutOverrides::on(ShortcutPlatform::Mac);
        assert_eq!(
            judge_for_action(&overrides, command_and('c')),
            Err(ActionKeysRefusal::Refused(ShortcutRefusal::HeldByFixed {
                keys: command_and('c'),
                holder: ShortcutCommand::Copy
            }))
        );
        let bare = KeyCombination::new(ShortcutKey::Character('k'), ShortcutModifiers::NONE);
        assert_eq!(
            judge_for_action(&overrides, bare),
            Err(ActionKeysRefusal::Refused(ShortcutRefusal::NeedsModifier))
        );
    }

    #[test]
    fn keys_a_menu_command_gave_up_are_free_for_an_action() {
        let mut overrides = ShortcutOverrides::on(ShortcutPlatform::Mac);
        overrides.set(Some(ShortcutOverride::NoKeys), ShortcutCommand::NewTab);
        assert_eq!(judge_for_action(&overrides, command_and('t')), Ok(()));
    }

    #[test]
    fn escape_cancels_and_delete_stores_no_keys() {
        let overrides = ShortcutOverrides::on(ShortcutPlatform::Mac);
        assert_eq!(
            answer(RecorderInput::Cancel, &overrides),
            ActionKeysAnswer::Cancel
        );
        assert_eq!(
            answer(RecorderInput::Clear, &overrides),
            ActionKeysAnswer::Store(None)
        );
    }

    #[test]
    fn a_refusal_is_noted_while_recording_and_the_panes_warning_only_once_it_ends() {
        let overrides = ShortcutOverrides::on(ShortcutPlatform::Mac);
        let keys = Some(control_option_s());
        let refusal = ActionKeysRefusal::HeldBy {
            keys: command_and('t'),
            holder: ShortcutCommand::NewTab,
        };

        assert_eq!(note(Some(&recording(None)), keys, &overrides), None);
        assert_eq!(
            note(Some(&recording(Some(refusal))), keys, &overrides),
            Some(ActionKeysNote::Refusal(refusal))
        );
        assert_eq!(
            note(None, keys, &overrides),
            Some(ActionKeysNote::Warning(control_option_s()))
        );
    }

    #[test]
    fn keys_with_command_carry_no_warning_and_no_keys_no_note() {
        let overrides = ShortcutOverrides::on(ShortcutPlatform::Mac);
        assert_eq!(note(None, Some(command_and('j')), &overrides), None);
        assert_eq!(note(None, None, &overrides), None);
    }

    #[test]
    fn keys_given_later_to_a_menu_command_show_as_held_by_it_under_the_action() {
        let mut overrides = ShortcutOverrides::on(ShortcutPlatform::Mac);
        overrides.set(
            Some(ShortcutOverride::Keys(control_option_s())),
            ShortcutCommand::NewTab,
        );
        assert_eq!(
            note(None, Some(control_option_s()), &overrides),
            Some(ActionKeysNote::Refusal(ActionKeysRefusal::HeldBy {
                keys: control_option_s(),
                holder: ShortcutCommand::NewTab
            }))
        );
    }
}
