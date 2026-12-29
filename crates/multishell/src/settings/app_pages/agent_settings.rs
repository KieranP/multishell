//! All Projects' Agent Settings page: the preferred agent, how it starts, and
//! the one that names tabs.

use std::rc::Rc;

use gpui::{AnyElement, App, Context, Window};
use multishell_core::integrations::agents::{CUSTOM_ID, agent};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_daemon::HostAgents;
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::settings_style::controls::glyph_slot;
use multishell_ui::components::settings_style::form::FormRow;

use crate::agent_launch::known_agents;
use crate::menus::keys_in_parentheses;
use crate::settings::choice_options::{
    agent_options, catalogue_agent_options, offered_or_saved_options,
};
use crate::settings::page_controls::{FieldSpec, write_store};
use crate::settings::page_rows::{
    FoundChoices, PopUpSetting, SwitchSetting, pop_up_row, saved, switch_row, titled,
};
use crate::settings::window::SettingsView;
use crate::words::t;

/// Rename agent's: the project's agent, then the agents this machine has and
/// the chosen one. A custom command cannot be asked for a name.
fn rename_agent_options(
    chosen: Option<&str>,
    agents: Option<&HostAgents>,
) -> Vec<(String, Option<String>)> {
    let mut options = vec![(t!("option-project-agent"), None)];
    options.extend(catalogue_agent_options(chosen, agents));
    options
}

fn rename_model_options(
    agent_id: Option<&str>,
    chosen: Option<&str>,
) -> Vec<(String, Option<String>)> {
    let models = agent_id.and_then(agent).map(|it| &it.one_shot.models);
    let models = models.into_iter().flatten().map(|it| it.id);
    offered_or_saved_options(t!("option-agent-default-model"), models, chosen)
}

fn rename_effort_options(
    agent_id: Option<&str>,
    model: Option<&str>,
    chosen: Option<&str>,
) -> Vec<(String, Option<String>)> {
    let efforts = agent_id
        .and_then(agent)
        .filter(|it| it.one_shot.takes_effort())
        .map(|it| it.one_shot.efforts(model))
        .unwrap_or_default();
    let efforts = efforts.iter().copied();
    offered_or_saved_options(t!("option-agent-default-effort"), efforts, chosen)
}

/// Where agents are looked up: the login shell's PATH, or why it stood aside.
fn agent_path_info(cx: &App) -> String {
    match known_agents(None, cx) {
        None => t!("agents-path-asking"),
        Some(found) => match &found.fallback_reason {
            Some(reason) => t!("agents-path-fallback", reason = reason.as_str()),
            None => t!(
                "agents-path-from-login-shell",
                shell = found.shell.display().to_string()
            ),
        },
    }
}

pub(super) fn groups(
    view: &mut SettingsView,
    workspace: &SavedWorkspace,
    colors: SettingsColors,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> Vec<AnyElement> {
    let preferred = workspace.global_agent_id().map(str::to_owned);
    let mut rows = vec![
        FoundChoices {
            id: "agents-preferred-agent",
            refresh_id: "agents-refresh",
            label: t!("agents-preferred-agent"),
            info: agent_path_info(cx),
            options: agent_options(preferred.as_deref(), known_agents(None, cx)),
            chosen: &preferred,
            write: Rc::new(|id: Option<String>, cx: &mut App| {
                write_store(|store| store.set_preferred_agent(id.as_deref()), cx);
            }),
        }
        .row(view, colors, cx),
    ];
    let has_agent = preferred.is_some();
    if preferred.as_deref() == Some(CUSTOM_ID) {
        rows.push(
            view.field_row(
                "agents-command",
                t!("label-command"),
                Some(t!("agents-command-info")),
                FieldSpec::new(
                    |cx| saved(cx, |it| it.custom_agent_command.clone()),
                    |text, cx| write_store(|store| store.set_custom_agent_command(text), cx),
                )
                .placeholder(t!("agents-command-prompt"))
                .monospaced(),
                window,
                cx,
            ),
        );
    } else {
        let flags_id = preferred.clone();
        let read_id = preferred.clone();
        // Each agent's field apart, so a change of agent shows its own.
        let field_id = match &preferred {
            Some(id) => format!("agents-flags-{id}"),
            None => "agents-flags".to_owned(),
        };
        rows.push(
            view.field_row(
                field_id,
                t!("agents-flags"),
                Some(t!("agents-flags-info")),
                FieldSpec::new(
                    move |cx| {
                        let id = read_id.clone().unwrap_or_default();
                        saved(cx, |it| {
                            it.agent_flags.get(&id).cloned().unwrap_or_default()
                        })
                    },
                    move |text, cx| {
                        if let Some(id) = &flags_id {
                            write_store(|store| store.set_agent_flags(text, id), cx);
                        }
                    },
                )
                .placeholder(t!("agents-flags-none"))
                .monospaced()
                .enabled(has_agent),
                window,
                cx,
            ),
        );
    }
    rows.push(switch_row(
        SwitchSetting {
            id: "agents-auto-start-tab",
            label: t!("agents-auto-start-tab"),
            info: t!(
                "agents-auto-start-tab-info",
                new_tab = keys_in_parentheses(
                    multishell_core::model::settings::ShortcutCommand::NewTab,
                    &workspace.shortcut_overrides
                ),
                shell_tab = keys_in_parentheses(
                    multishell_core::model::settings::ShortcutCommand::NewShellTab,
                    &workspace.shortcut_overrides
                )
            ),
            is_on: workspace.auto_starts_agent,
            is_enabled: has_agent,
            write: |is_on, cx| write_store(|store| store.set_auto_starts_agent(is_on), cx),
        },
        colors,
    ));
    rows.push(switch_row(
        SwitchSetting {
            id: "agents-auto-start-create",
            label: t!("agents-auto-start-create"),
            info: t!("agents-auto-start-create-info"),
            is_on: workspace.auto_starts_agent_on_create,
            is_enabled: has_agent,
            write: |is_on, cx| {
                write_store(|store| store.set_auto_starts_agent_on_create(is_on), cx)
            },
        },
        colors,
    ));
    if !has_agent {
        rows.push(FormRow::Caption(t!("settings-agent-needed-above").into()));
    }
    let rename = auto_rename_rows(view, workspace, colors, cx);
    vec![
        titled(t!("agents-section-preferred"), rows, colors),
        titled(t!("agents-auto-rename"), rename, colors),
    ]
}

fn auto_rename_rows(
    view: &mut SettingsView,
    workspace: &SavedWorkspace,
    colors: SettingsColors,
    cx: &mut Context<SettingsView>,
) -> Vec<FormRow> {
    let rename_agent = workspace.rename_agent_id.clone();
    let agent_row = FoundChoices {
        id: "agents-rename-agent",
        refresh_id: "agents-rename-refresh",
        label: t!("agents-rename-agent"),
        info: t!("agents-rename-agent-info"),
        options: rename_agent_options(rename_agent.as_deref(), known_agents(None, cx)),
        chosen: &rename_agent,
        write: Rc::new(|id: Option<String>, cx: &mut App| {
            write_store(|store| store.set_rename_agent(id.as_deref()), cx);
        }),
    }
    .row(view, colors, cx);
    let model = workspace.rename_model.clone();
    let model_options = rename_model_options(rename_agent.as_deref(), model.as_deref());
    let effort = workspace.rename_effort.clone();
    let effort_options =
        rename_effort_options(rename_agent.as_deref(), model.as_deref(), effort.as_deref());
    let one_shot = rename_agent
        .as_deref()
        .and_then(agent)
        .map(|it| &it.one_shot);
    let model_row = pop_up_row(
        PopUpSetting {
            id: "agents-rename-model",
            label: t!("agents-rename-model"),
            info: t!("agents-rename-model-info"),
            options: model_options,
            chosen: &model,
            is_enabled: one_shot.is_some(),
            write: Rc::new(|model: Option<String>, cx: &mut App| {
                write_store(|store| store.set_rename_model(model.as_deref()), cx);
            }),
            beside: Some(glyph_slot()),
        },
        view,
        colors,
        cx,
    );
    let effort_row = pop_up_row(
        PopUpSetting {
            id: "agents-rename-effort",
            label: t!("agents-rename-effort"),
            info: t!("agents-rename-effort-info"),
            options: effort_options,
            chosen: &effort,
            is_enabled: one_shot.is_some_and(|it| it.takes_effort()),
            write: Rc::new(|effort: Option<String>, cx: &mut App| {
                write_store(|store| store.set_rename_effort(effort.as_deref()), cx);
            }),
            beside: Some(glyph_slot()),
        },
        view,
        colors,
        cx,
    );
    vec![agent_row, model_row, effort_row]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_model_lists_the_agents_models_and_keeps_a_saved_one_it_dropped() {
        let options = rename_model_options(Some("claude"), Some("retired-model"));
        let ids: Vec<Option<&str>> = options.iter().map(|(_, id)| id.as_deref()).collect();
        assert_eq!(
            ids,
            [
                None,
                Some("fable"),
                Some("opus"),
                Some("sonnet"),
                Some("haiku"),
                Some("retired-model")
            ]
        );
    }

    #[test]
    fn rename_effort_offers_only_the_default_for_an_agent_with_no_effort_flag() {
        let claude = rename_effort_options(Some("claude"), Some("opus"), None);
        assert!(claude.len() > 1);
        let unknown = rename_effort_options(Some("no-such-agent"), None, None);
        assert_eq!(unknown, [(t!("option-agent-default-effort"), None)]);
    }
}
