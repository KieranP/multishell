//! The Actions page's edits that move an action's open tabs with its name.

use gpui::App;
use multishell_core::model::project::ProjectId;
use multishell_core::model::settings::{ActionTabChange, ProjectSettings};
use uuid::Uuid;

use crate::shared_settings::file_actions;
use crate::workspace_state::{change, saved_workspace};

/// The name the row has now, which is its own still where `name` is refused.
pub(crate) fn rename_action(project: &ProjectId, row: Uuid, name: &str, cx: &mut App) -> String {
    let Some(mut settings) = settings_of(project, cx) else {
        return String::new();
    };
    match settings.rename_action(row, name, file_actions(project, cx)) {
        Some(renamed) => {
            write(project, settings, &renamed.tab_changes, cx);
            renamed.name
        }
        None => settings
            .actions
            .iter()
            .find(|it| it.row == row)
            .map(|it| it.name.clone())
            .unwrap_or_default(),
    }
}

pub(crate) fn remove_action(project: &ProjectId, row: Uuid, cx: &mut App) {
    let Some(mut settings) = settings_of(project, cx) else {
        return;
    };
    let tab_changes = settings.remove_action(row, file_actions(project, cx));
    write(project, settings, &tab_changes, cx);
}

fn settings_of(project: &ProjectId, cx: &App) -> Option<ProjectSettings> {
    let project = saved_workspace(cx)?.project(project)?;
    Some(project.settings.clone())
}

/// In one change, so nothing sees a tab under a name no action has.
fn write(
    project: &ProjectId,
    settings: ProjectSettings,
    tab_changes: &[ActionTabChange],
    cx: &mut App,
) {
    change(cx, |store| {
        store.set_project_settings(project, settings);
        store.change_action_tabs(tab_changes, project);
    });
}
