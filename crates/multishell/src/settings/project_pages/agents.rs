//! A project's Agents page: its agent, its flags and when it starts.

use gpui::{AnyElement, Context, Window};
use multishell_core::integrations::agents::{CUSTOM_ID, NONE_ID};
use multishell_core::model::settings::ShortcutCommand;
use multishell_ui::components::settings_style::form::FormRow;

use super::ProjectPage;
use super::override_rows::{PopUpOverride, SwitchOverride, TextOverride};
use crate::agent_launch::known_agents;
use crate::menus::keys_in_parentheses;
use crate::settings::choice_options::{agent_options, title_of};
use crate::settings::inherited::{FollowedValue, Inherited};
use crate::settings::location::SettingsSection;
use crate::settings::window::SettingsView;
use crate::words::t;

impl ProjectPage<'_> {
    pub(super) fn agents(
        &self,
        view: &mut SettingsView,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Vec<AnyElement> {
        let settings = self.settings();
        let host_agents = known_agents(self.project.host.as_deref(), cx);
        let global_agent = self.workspace.global_agent_id().map(str::to_owned);
        let global_title = title_of(
            &agent_options(global_agent.as_deref(), host_agents),
            &global_agent,
        );
        let agent_id = self
            .workspace
            .effective_agent_id(self.project)
            .map(str::to_owned);
        let is_global_agent = agent_id == global_agent;
        let options = agent_options(agent_id.as_deref(), host_agents);
        let own_agent = settings
            .preferred_agent_id
            .is_some()
            .then(|| agent_id.clone());
        let agent = self.pop_up_row(
            view,
            PopUpOverride {
                id: "project-preferred-agent",
                label: t!("project-preferred-agent"),
                info: t!(
                    "project-preferred-agent-info",
                    keys = keys_in_parentheses(
                        ShortcutCommand::NewAgentTab,
                        &self.workspace.shortcut_overrides
                    )
                ),
                followed: FollowedValue::global(global_title)
                    .set_on(SettingsSection::AgentSettings),
                seed: global_agent,
                options,
                own: own_agent,
                refresh_button_id: Some("project-agent-refresh"),
                set: |settings, choice| {
                    settings.preferred_agent_id =
                        choice.map(|id| id.unwrap_or_else(|| NONE_ID.to_owned()));
                },
            },
            cx,
        );
        // A custom command is written with its own flags.
        let flags = (agent_id.as_deref() != Some(CUSTOM_ID))
            .then(|| self.flags_row(view, agent_id.as_deref(), is_global_agent, window, cx));
        let auto_start_tab = Inherited::new(
            self.file_in_force.auto_starts_agent,
            self.workspace.auto_starts_agent_globally(),
        );
        let tab = self.switch_row(
            SwitchOverride {
                id: "project-auto-start-tab",
                label: t!("agents-auto-start-tab"),
                info: t!("project-auto-start-tab-info"),
                followed: auto_start_tab,
                set_on: Some(SettingsSection::AgentSettings),
                own: settings.auto_starts_agent,
                is_enabled: true,
                caption: None,
                set: |settings, value| settings.auto_starts_agent = value,
            },
            cx,
        );
        let auto_start_create = Inherited::new(
            self.file_in_force.auto_starts_agent_on_create,
            self.workspace.auto_starts_agent_on_create_globally(),
        );
        let create = self.switch_row(
            SwitchOverride {
                id: "project-auto-start-create",
                label: t!("agents-auto-start-create"),
                info: t!("project-auto-start-create-info"),
                followed: auto_start_create,
                set_on: Some(SettingsSection::AgentSettings),
                own: settings.auto_starts_agent_on_create,
                is_enabled: true,
                caption: None,
                set: |settings, value| settings.auto_starts_agent_on_create = value,
            },
            cx,
        );
        vec![
            self.table(
                t!("agents-section-preferred"),
                [Some(agent), flags, Some(tab), Some(create)]
                    .into_iter()
                    .flatten()
                    .collect(),
            ),
        ]
    }

    fn flags_row(
        &self,
        view: &mut SettingsView,
        agent_id: Option<&str>,
        is_global_agent: bool,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> FormRow {
        let global_flags = agent_id
            .and_then(|id| self.workspace.agent_flags.get(id).cloned())
            .unwrap_or_default();
        let seed_flags = global_flags.clone();
        let followed = FollowedValue::global(match global_flags.trim().is_empty() {
            true => t!("agents-flags-none"),
            false => global_flags,
        });
        // Agent settings edits the flags of the agent chosen there, and no other's.
        let followed = match agent_id.is_some() && is_global_agent {
            true => followed.set_on(SettingsSection::AgentSettings),
            false => followed,
        };
        self.text_row(
            view,
            TextOverride {
                id: "project-flags",
                label: t!("project-flags"),
                info: t!("project-flags-info"),
                followed,
                seed: seed_flags,
                placeholder: Some(t!("agents-flags-none")),
                is_monospaced: true,
                caption: None,
                read: |settings| settings.agent_flags.as_deref(),
                set: |settings, text| settings.agent_flags = text,
            },
            window,
            cx,
        )
    }
}
