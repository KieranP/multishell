//! A project's Terminal page: its shell, and when a worktree opens one by itself.

use gpui::{AnyElement, Context};
use multishell_core::integrations::shells::LOGIN_SHELL_ID;

use super::ProjectPage;
use super::override_rows::{PopUpOverride, SwitchOverride};
use crate::settings::choice_options::{shell_options, title_of};
use crate::settings::host_tools::known_shells;
use crate::settings::inherited::{FollowedValue, Inherited};
use crate::settings::location::SettingsSection;
use crate::settings::window::SettingsView;
use crate::words::t;

impl ProjectPage<'_> {
    pub(super) fn terminal(
        &self,
        view: &mut SettingsView,
        cx: &mut Context<SettingsView>,
    ) -> Vec<AnyElement> {
        let settings = self.settings();
        let host = self.project.host.as_deref();
        let shells = known_shells(host, cx).cloned();
        let global_shell = self.workspace.global_shell_id_for(self.project);
        let global_shell = global_shell.map(str::to_owned);
        let global_title = title_of(
            &shell_options(global_shell.as_deref(), shells.as_ref()),
            &global_shell,
        );
        let followed_shell = match host {
            None => FollowedValue::global(global_title).set_on(SettingsSection::Terminal),
            Some(_) => FollowedValue::global(global_title),
        };
        let own_shell = settings
            .preferred_shell_id
            .clone()
            .map(|it| if it == LOGIN_SHELL_ID { None } else { Some(it) });
        let options = shell_options(
            own_shell.as_ref().and_then(|it| it.as_deref()),
            shells.as_ref(),
        );
        let shell = self.pop_up_row(
            view,
            PopUpOverride {
                id: "project-default-shell",
                label: t!("project-default-shell"),
                info: t!("project-default-shell-info"),
                followed: followed_shell,
                seed: global_shell,
                options,
                own: own_shell,
                refresh_button_id: Some("project-shell-refresh"),
                set: |settings, choice| {
                    settings.preferred_shell_id =
                        choice.map(|id| id.unwrap_or_else(|| LOGIN_SHELL_ID.to_owned()));
                },
            },
            cx,
        );
        let open_on_select = Inherited::new(
            self.file_in_force.opens_terminal_on_select,
            self.workspace.opens_terminal_on_select,
        );
        let select = self.switch_row(
            SwitchOverride {
                id: "project-open-on-select",
                label: t!("terminal-open-on-select"),
                info: t!("project-open-on-select-info"),
                followed: open_on_select,
                set_on: Some(SettingsSection::Terminal),
                own: settings.opens_terminal_on_select,
                is_enabled: true,
                caption: None,
                set: |settings, value| settings.opens_terminal_on_select = value,
            },
            cx,
        );
        let open_on_create = Inherited::new(
            self.file_in_force.opens_terminal_on_create,
            self.workspace.opens_terminal_on_create,
        );
        let create = self.switch_row(
            SwitchOverride {
                id: "project-open-on-create",
                label: t!("terminal-open-on-create"),
                info: t!("project-open-on-create-info"),
                followed: open_on_create,
                set_on: Some(SettingsSection::Terminal),
                own: settings.opens_terminal_on_create,
                is_enabled: true,
                caption: None,
                set: |settings, value| settings.opens_terminal_on_create = value,
            },
            cx,
        );
        vec![
            self.table(t!("terminal-section-new-tabs"), vec![shell]),
            self.table(t!("terminal-section-first-terminal"), vec![select, create]),
        ]
    }
}
