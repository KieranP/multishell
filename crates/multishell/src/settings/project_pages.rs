//! A project's pages: its own values beside the global ones they override, its hooks, actions and
//! integrations.

mod actions;
mod agents;
mod general;
mod hooks;
mod integrations;
mod override_rows;
mod terminal;
mod worktrees;

use std::rc::Rc;

use gpui::{AnyElement, App, Context, Entity, Window};
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::settings::{ProjectSettings, SharedProjectSettings};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::text_field::TextField;

use super::location::SettingsSection;
use super::page_controls::FieldShape;
use super::trust_card::trust_card;
use super::window::SettingsView;
use crate::shared_settings::{project_in_force, settings_in_file};
use crate::workspace_state::{change_project_settings, listed_project, saved_workspace};

/// The page's groups for `section` in the project at `id`.
pub(super) fn groups(
    view: &mut SettingsView,
    id: &ProjectId,
    section: SettingsSection,
    colors: SettingsColors,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> Vec<AnyElement> {
    let Some(workspace) = saved_workspace(cx).cloned() else {
        return Vec::new();
    };
    let Some(project) = workspace.project(id).cloned() else {
        return Vec::new();
    };
    let file = settings_in_file(id, cx).cloned().unwrap_or_default();
    let page = ProjectPage {
        workspace: &workspace,
        project: &project,
        in_force: project_in_force(&project, cx),
        file_in_force: project.settings.shared_settings_in_force(&file),
        file,
        colors,
    };
    let trust = trust_card(&project, section, colors, cx);
    let groups = match section {
        SettingsSection::General => page.general(view, window, cx),
        SettingsSection::Worktrees => page.worktrees(view, window, cx),
        SettingsSection::HooksCreate => page.hooks_create(view, window, cx),
        SettingsSection::HooksDelete => page.hooks_delete(view, window, cx),
        SettingsSection::HooksEnvironment => page.hooks_environment(),
        SettingsSection::Terminal => page.terminal(view, cx),
        SettingsSection::Agents => page.agents(view, window, cx),
        SettingsSection::Actions => page.actions(view, window, cx),
        SettingsSection::Integrations => page.integrations(cx),
        _ => Vec::new(),
    };
    trust.into_iter().chain(groups).collect()
}

fn project_settings(id: &ProjectId, cx: &App) -> ProjectSettings {
    listed_project(id, cx)
        .map(|it| it.settings.clone())
        .unwrap_or_default()
}

struct ProjectPage<'a> {
    workspace: &'a SavedWorkspace,
    project: &'a Project,
    in_force: Project,
    /// What the repository's file says, trusted or not.
    file: SharedProjectSettings,
    file_in_force: SharedProjectSettings,
    colors: SettingsColors,
}

impl ProjectPage<'_> {
    fn id(&self) -> ProjectId {
        self.project.id().clone()
    }

    fn settings(&self) -> &ProjectSettings {
        &self.project.settings
    }

    /// A field over the project's own settings, each edit written as typed.
    #[expect(clippy::too_many_arguments, reason = "each is one part of the field")]
    fn field(
        &self,
        view: &mut SettingsView,
        id: &str,
        label: String,
        placeholder: Option<String>,
        shape: FieldShape,
        read: impl Fn(&ProjectSettings) -> String + 'static,
        write: impl Fn(&mut ProjectSettings, &str) + 'static,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Entity<TextField> {
        let written = self.id();
        let read_from = written.clone();
        view.field(
            id,
            label,
            move |cx| read(&project_settings(&read_from, cx)),
            placeholder,
            shape,
            Rc::new(move |text, cx| {
                change_project_settings(&written, |settings| write(settings, text), cx)
            }),
            window,
            cx,
        )
    }
}
