//! The Shortcuts page: each menu's commands beside their default keys and the
//! user's, recorded in place; docs/design/shortcuts.md has the rules.

use gpui::{AnyElement, App, Context, Keystroke, SharedString, div, prelude::*, px, svg};
use multishell_core::model::settings::{
    KeyCombination, ShortcutCommand, ShortcutOverride, ShortcutOverrides, ShortcutPlatform,
};
use multishell_ui::components::screen_reader::{ScreenReaderText, read_text};
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::settings_style::controls::{
    SettingsButtonStyle, keys_button, keys_face, text_button,
};
use multishell_ui::components::settings_style::form::{
    CONTROL_TEXT_SIZE, FormRow, SMALL_LINE_HEIGHT, SMALL_TEXT_SIZE, group,
};
use multishell_ui::icons::Icon;

use super::location::SettingsSection;
use super::override_table::{
    column_headings, global_value, override_columns, override_start_button, put_back_button,
    setting_name,
};
use super::shortcuts::{
    RecordedKeys, RecorderInput, command_title, follow_default, groups_of, holder_of_default,
    recorder_input, recorder_text, refusal_text, remove_keys, save, take_keys, warning_text,
};
use super::window::{KeysEdit, SettingsView};
use crate::menus::shortcuts_in_force;
use crate::words::t;

/// The reset arrow: done, or a question where another command holds the default.
fn reset_keys(command: ShortcutCommand, cx: &mut App) -> Option<RecordedKeys> {
    let Some(default) = shortcuts_in_force(cx).default_keys(command) else {
        follow_default(command, cx);
        return None;
    };
    take_keys(command, default, cx).filter(|it| matches!(it, RecordedKeys::Taken { .. }))
}

/// Restore Defaults in the header, asking once in place before it clears every change.
pub(super) fn restore_button(
    is_asking: bool,
    colors: SettingsColors,
    cx: &Context<SettingsView>,
) -> AnyElement {
    let is_changed = !shortcuts_in_force(cx).is_empty();
    if is_asking {
        return div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(
                read_text("restore-question", t!("shortcuts-restore-question"))
                    .text_size(px(SMALL_TEXT_SIZE))
                    .text_color(colors.secondary_text)
                    .whitespace_nowrap(),
            )
            .child(
                text_button(
                    "shortcuts-restore-cancel",
                    t!("action-cancel"),
                    SettingsButtonStyle::Plain,
                    true,
                    colors,
                )
                .on_click(cx.listener(|view, _, _, cx| {
                    view.end_recording(cx);
                })),
            )
            .child(
                text_button(
                    "shortcuts-restore",
                    t!("shortcuts-restore"),
                    SettingsButtonStyle::Destructive,
                    true,
                    colors,
                )
                .on_click(cx.listener(|view, _, _, cx| {
                    save(ShortcutOverrides::on(shortcuts_in_force(cx).platform()), cx);
                    view.end_recording(cx);
                })),
            )
            .into_any_element();
    }
    text_button(
        "shortcuts-restore-defaults",
        t!("shortcuts-restore-defaults"),
        SettingsButtonStyle::Plain,
        is_changed,
        colors,
    )
    .debug_selector(|| "shortcuts-restore-defaults".to_owned())
    .when(is_changed, |button| {
        button.on_click(cx.listener(|view, _, _, cx| {
            view.keys_edit = Some(KeysEdit::AskingToRestore);
            cx.notify();
        }))
    })
    .into_any_element()
}

/// The part's cards, the first heading the columns the rest share.
pub(super) fn groups(
    view: &SettingsView,
    section: SettingsSection,
    colors: SettingsColors,
    cx: &Context<SettingsView>,
) -> Vec<AnyElement> {
    let overrides = shortcuts_in_force(cx);
    groups_of(section)
        .iter()
        .enumerate()
        .map(|(index, commands)| {
            let headings = (index == 0).then(|| {
                column_headings(
                    SharedString::default(),
                    t!("shortcuts-column-default").into(),
                    t!("shortcuts-column-yours").into(),
                    colors,
                )
            });
            let rows = commands
                .iter()
                .map(|command| FormRow::Row(row(view, *command, &overrides, colors, cx)));
            group(None, headings.into_iter().chain(rows).collect(), colors)
        })
        .collect()
}

fn recording_hint(platform: ShortcutPlatform) -> String {
    match platform {
        ShortcutPlatform::Linux => t!("shortcuts-recording-hint-linux"),
        ShortcutPlatform::Mac => t!("shortcuts-recording-hint"),
    }
}

pub(super) fn keys_note(id: &'static str, text: String, color: gpui::Hsla) -> AnyElement {
    read_text(id, text)
        .text_size(px(SMALL_TEXT_SIZE))
        .line_height(px(SMALL_LINE_HEIGHT))
        .text_color(color)
        .into_any_element()
}

/// A command's title, its default keys, and the user's, recorded in place.
fn row(
    view: &SettingsView,
    command: ShortcutCommand,
    overrides: &ShortcutOverrides,
    colors: SettingsColors,
    cx: &Context<SettingsView>,
) -> AnyElement {
    let is_changed = overrides.get(command).is_some();
    let (is_recording, recorded) = match view.keys_edit {
        Some(KeysEdit::Recording { command: it, met }) if it == command => (true, met),
        _ => (false, None),
    };
    let platform = overrides.platform();
    let label = |keys: Option<KeyCombination>| {
        keys.map_or_else(|| t!("shortcuts-none"), |it| it.label(platform))
    };
    let default_label = label(overrides.default_keys(command));
    let title = command_title(command);
    let id = command.word();
    let change_help = t!("shortcuts-change-help", command = title.clone());
    let own: Vec<AnyElement> = if command.is_fixed() {
        vec![
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(7.5))
                .text_size(px(CONTROL_TEXT_SIZE))
                .text_color(colors.secondary_text)
                .child(
                    svg()
                        .path(Icon::LockOutline.path())
                        .size(px(11.5))
                        .text_color(colors.secondary_text),
                )
                .child(read_text("fixed", t!("shortcuts-fixed")))
                .into_any_element(),
        ]
    } else if let Some(RecordedKeys::Taken { keys, .. }) = recorded {
        let keys = keys.label(platform);
        vec![
            keys_face(id, keys.clone(), false, colors)
                .bg(gpui::transparent_black())
                .border_color(gpui::transparent_black())
                .shadow_none()
                .text_color(colors.secondary_text)
                .reads_as(keys)
                .into_any_element(),
        ]
    } else if is_recording {
        let held = recorder_text(view.held_modifiers, platform);
        vec![
            keys_face(id, held, true, colors)
                .reads_as(t!("shortcuts-type"))
                .into_any_element(),
        ]
    } else if is_changed {
        vec![
            keys_button(id, label(overrides.keys(command)), change_help, colors)
                .on_click(cx.listener(move |view, _, _, cx| view.start_recording(command, cx)))
                .into_any_element(),
            put_back_button(
                SharedString::from(format!("{id}-reset")),
                t!("shortcuts-reset-help", keys = default_label.clone()),
                colors,
            )
            .debug_selector(move || format!("{id}-reset"))
            .on_click(cx.listener(move |view, _, _, cx| {
                let met = reset_keys(command, cx);
                view.keys_edit = met.map(|_| KeysEdit::Recording { command, met });
                cx.notify();
            }))
            .into_any_element(),
        ]
    } else {
        vec![
            override_start_button(id, change_help, colors)
                .on_click(cx.listener(move |view, _, _, cx| view.start_recording(command, cx)))
                .into_any_element(),
        ]
    };
    let mut notes: Vec<AnyElement> = Vec::new();
    match recorded {
        Some(RecordedKeys::Taken { keys, holder }) => notes.push(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(div().flex_1().child(keys_note(
                    "taken",
                    t!(
                        "shortcuts-taken",
                        keys = keys.label(platform),
                        command = command_title(holder)
                    ),
                    colors.warning,
                )))
                .child(
                    text_button(
                        SharedString::from(format!("{id}-cancel")),
                        t!("action-cancel"),
                        SettingsButtonStyle::Plain,
                        true,
                        colors,
                    )
                    .on_click(cx.listener(|view, _, _, cx| view.end_recording(cx))),
                )
                .child(
                    text_button(
                        SharedString::from(format!("{id}-replace")),
                        t!("shortcuts-replace"),
                        SettingsButtonStyle::Prominent,
                        true,
                        colors,
                    )
                    .debug_selector(move || format!("{id}-replace"))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.replace_keys(command, keys, cx);
                    })),
                )
                .into_any_element(),
        ),
        Some(RecordedKeys::Refused(refusal)) => {
            notes.push(keys_note(
                "refusal",
                refusal_text(refusal, platform),
                colors.destructive,
            ));
            notes.push(keys_note(
                "hint",
                recording_hint(platform),
                colors.secondary_text,
            ));
        }
        None if is_recording => {
            notes.push(keys_note(
                "hint",
                recording_hint(platform),
                colors.secondary_text,
            ));
        }
        None => {
            if let Some(ShortcutOverride::Keys(keys)) = overrides.get(command)
                && let Some(warning) = warning_text(keys, platform)
            {
                notes.push(keys_note("warning", warning, colors.warning));
            }
            if let Some(holder) = holder_of_default(overrides, command) {
                notes.push(keys_note(
                    "default-taken",
                    t!(
                        "shortcuts-default-taken",
                        keys = default_label.clone(),
                        command = command_title(holder)
                    ),
                    colors.warning,
                ));
            }
        }
    }
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(override_columns(
            setting_name(title, is_changed, colors),
            global_value(default_label, colors),
            own,
        ))
        .children(notes)
        .into_any_element()
}

/// Records keys on the row in place of the window's own bindings, the menus
/// included, while a row records.
pub(super) fn intercept(
    view: &mut SettingsView,
    keystroke: &Keystroke,
    cx: &mut Context<SettingsView>,
) -> bool {
    let command = match view.keys_edit {
        Some(KeysEdit::Recording { command, met })
            if !matches!(met, Some(RecordedKeys::Taken { .. })) =>
        {
            command
        }
        _ => return false,
    };
    let Some(input) = recorder_input(keystroke) else {
        return true;
    };
    match input {
        RecorderInput::Cancel => view.end_recording(cx),
        RecorderInput::Clear => {
            remove_keys(command, cx);
            view.end_recording(cx);
        }
        RecorderInput::Keys(keys) => {
            let met = take_keys(command, keys, cx);
            view.keys_edit = met.map(|_| KeysEdit::Recording { command, met });
            cx.notify();
        }
    }
    true
}
