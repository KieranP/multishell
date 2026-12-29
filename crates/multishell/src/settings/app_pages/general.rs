//! All Projects' General page: the editor, hidden files, and where the state is saved.

use std::rc::Rc;

use gpui::{AnyElement, App, Context, Window};
use multishell_core::integrations::editors::{self, EDITORS};
use multishell_core::model::settings::ShortcutCommand;
use multishell_core::model::workspace::SavedWorkspace;
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::settings_style::controls::path_text;
use multishell_ui::components::settings_style::form::labelled_row;

use crate::abbreviated_path::abbreviated_path;
use crate::account_folders::home_directory;
use crate::editor_detection::{EditorDetection, known_editors};
use crate::menus::keys_in_parentheses;
use crate::settings::choice_options::installed_or_chosen_options;
use crate::settings::page_controls::{FieldSpec, write_store};
use crate::settings::page_rows::{
    FoundChoices, SwitchSetting, reveal_button, saved, switch_row, titled,
};
use crate::settings::window::SettingsView;
use crate::words::t;

pub(super) fn groups(
    view: &mut SettingsView,
    workspace: &SavedWorkspace,
    colors: SettingsColors,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> Vec<AnyElement> {
    let chosen = workspace.global_editor_id().map(str::to_owned);
    let editor_info = t!(
        "general-editor-info",
        keys = keys_in_parentheses(ShortcutCommand::OpenInEditor, &workspace.shortcut_overrides,)
    );
    let mut editor_rows = vec![
        FoundChoices {
            id: "general-editor",
            refresh_id: "general-editor-refresh",
            label: t!("general-editor"),
            info: editor_info,
            options: editor_options(chosen.as_deref(), &known_editors(cx)),
            chosen: &chosen,
            write: Rc::new(|id: Option<String>, cx: &mut App| {
                write_store(|store| store.set_preferred_editor(id.as_deref()), cx);
            }),
        }
        .row(view, colors, cx),
    ];
    if chosen.as_deref() == Some(editors::CUSTOM_ID) {
        editor_rows.push(
            view.field_row(
                "general-editor-command",
                t!("label-command"),
                Some(t!("general-editor-command-info")),
                FieldSpec::new(
                    |cx| saved(cx, |it| it.custom_editor_command.clone()),
                    |text, cx| write_store(|store| store.set_custom_editor_command(text), cx),
                )
                .placeholder(t!("general-editor-command-prompt"))
                .monospaced(),
                window,
                cx,
            ),
        );
    }
    let shows_ignored = workspace.shows_ignored_files;
    let hidden_files = switch_row(
        SwitchSetting {
            id: "general-show-hidden-files",
            label: t!("general-show-hidden-files"),
            info: t!("general-show-hidden-files-info"),
            is_on: shows_ignored,
            is_enabled: true,
            write: |is_on, cx| write_store(|store| store.set_shows_ignored_files(is_on), cx),
        },
        colors,
    );
    let state_file = crate::account_folders::state_paths().map(|it| it.state_file());
    let shown_path = state_file
        .as_deref()
        .map(|path| abbreviated_path(path, home_directory().as_deref()))
        .unwrap_or_default();
    let mut storage_controls = vec![path_text(shown_path.into(), colors)];
    if let Some(path) = state_file {
        storage_controls.push(reveal_button("general-reveal-state-file", path, colors));
    }
    vec![
        titled(t!("general-section-editor"), editor_rows, colors),
        titled(
            t!("general-section-files-panel"),
            vec![hidden_files],
            colors,
        ),
        titled(
            t!("general-section-storage"),
            vec![labelled_row(
                "general-state-file",
                t!("general-state-file"),
                Some(t!("general-state-file-info").into()),
                storage_controls,
                colors,
            )],
            colors,
        ),
    ]
}

/// The editor pop-up: none, what this machine has, then the custom command. The chosen id is kept
/// where it is missing or unknown, or the title would be blank.
fn editor_options(
    chosen: Option<&str>,
    detection: &EditorDetection,
) -> Vec<(String, Option<String>)> {
    let mut options = vec![(t!("option-none"), None)];
    options.extend(installed_or_chosen_options(
        EDITORS.iter().map(|it| (it.id, it.name)),
        chosen.filter(|it| *it != editors::CUSTOM_ID),
        |id| detection.is_installed(id),
        |name| t!("option-not-installed", name = name),
    ));
    options.push((
        t!("option-custom-command-item"),
        Some(editors::CUSTOM_ID.to_owned()),
    ));
    options
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor_ids(options: &[(String, Option<String>)]) -> Vec<Option<&str>> {
        options.iter().map(|it| it.1.as_deref()).collect()
    }

    #[test]
    fn the_editor_list_holds_none_what_is_installed_and_the_custom_command() {
        let zed_only = EditorDetection::new(&[], |bundle| bundle == "dev.zed.Zed");
        let options = editor_options(None, &zed_only);
        assert_eq!(editor_ids(&options), [None, Some("zed"), Some("custom")]);
        assert_eq!(options[1].0, "Zed");
    }

    #[test]
    fn a_chosen_editor_this_machine_lacks_is_listed_in_catalogue_order_marked() {
        let zed_only = EditorDetection::new(&[], |bundle| bundle == "dev.zed.Zed");
        let options = editor_options(Some("vscode"), &zed_only);
        assert_eq!(
            editor_ids(&options),
            [None, Some("vscode"), Some("zed"), Some("custom")]
        );
        assert_eq!(
            options[1].0,
            t!("option-not-installed", name = "Visual Studio Code")
        );
    }

    #[test]
    fn the_editor_list_keeps_a_saved_editor_this_build_does_not_know() {
        let options = editor_options(Some("future-editor"), &EditorDetection::default());
        assert_eq!(
            editor_ids(&options),
            [None, Some("future-editor"), Some("custom")]
        );
    }
}
