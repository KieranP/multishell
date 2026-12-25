//! All Projects' Agent Settings page: the preferred agent, how it starts, and
//! the one that names tabs.

use std::rc::Rc;

use gpui::{AnyElement, App, Context, Window};
use multishell_core::integrations::agents::{AGENTS, CUSTOM_ID, agent, effective_id};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_daemon::HostAgents;
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::settings_style::controls::glyph_slot;
use multishell_ui::components::settings_style::form::{FormRow, labelled_row};

use super::{FoundChoices, agent_options, catalogue_agent_options, saved, title_of, titled};
use crate::agent_launch::known_agents;
use crate::menus::keys_in_parentheses;
use crate::settings::window::{FieldSpec, SettingsView, write_store};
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

/// Rename model's: the agent's default, its listed models, and a saved one
/// since dropped from the list, kept as written.
fn rename_model_options(
    agent_id: Option<&str>,
    chosen: Option<&str>,
) -> Vec<(String, Option<String>)> {
    let mut options = vec![(t!("option-agent-default-model"), None)];
    let listed = agent_id
        .and_then(agent)
        .map(|it| it.one_shot.models.clone())
        .unwrap_or_default();
    for model in &listed {
        options.push((model.id.to_owned(), Some(model.id.to_owned())));
    }
    if let Some(model) = chosen.filter(|it| !listed.iter().any(|listed| listed.id == *it)) {
        options.push((model.to_owned(), Some(model.to_owned())));
    }
    options
}

/// Rename effort's: the agent's default, then what the model takes, and a
/// saved one it no longer does, kept as written.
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
    let unlisted = chosen.filter(|it| !efforts.contains(it));
    std::iter::once((t!("option-agent-default-effort"), None))
        .chain(
            efforts
                .iter()
                .copied()
                .chain(unlisted)
                .map(|it| (it.to_owned(), Some(it.to_owned()))),
        )
        .collect()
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
    let preferred = effective_id(workspace.preferred_agent_id.as_deref(), None).map(str::to_owned);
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
        let field_id: &'static str = match preferred.as_deref() {
            Some(id) => agent(id).map_or("agents-flags", |it| flags_field_id(it.id)),
            None => "agents-flags",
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
    rows.push(view.switch_row(
        "agents-auto-start-tab",
        t!("agents-auto-start-tab"),
        Some(t!(
            "agents-auto-start-tab-info",
            new_tab = keys_in_parentheses(
                multishell_core::model::settings::ShortcutCommand::NewTab,
                &workspace.shortcut_overrides
            ),
            shell_tab = keys_in_parentheses(
                multishell_core::model::settings::ShortcutCommand::NewShellTab,
                &workspace.shortcut_overrides
            )
        )),
        workspace.auto_starts_agent,
        has_agent,
        |is_on, cx| write_store(|store| store.set_auto_starts_agent(is_on), cx),
        colors,
    ));
    rows.push(view.switch_row(
        "agents-auto-start-create",
        t!("agents-auto-start-create"),
        Some(t!("agents-auto-start-create-info")),
        workspace.auto_starts_agent_on_create,
        has_agent,
        |is_on, cx| write_store(|store| store.set_auto_starts_agent_on_create(is_on), cx),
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

/// Each agent's flags field apart, so a change of agent shows its own.
fn flags_field_id(agent_id: &str) -> &'static str {
    AGENTS
        .iter()
        .position(|it| it.id == agent_id)
        .and_then(|index| FLAGS_FIELD_IDS.get(index).copied())
        .unwrap_or("agents-flags")
}

const FLAGS_FIELD_IDS: [&str; 8] = [
    "agents-flags-0",
    "agents-flags-1",
    "agents-flags-2",
    "agents-flags-3",
    "agents-flags-4",
    "agents-flags-5",
    "agents-flags-6",
    "agents-flags-7",
];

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
    let model_title = title_of(&model_options, &model);
    let model_items = view.choices(
        model_options,
        &model,
        Rc::new(|model: Option<String>, cx: &mut App| {
            write_store(|store| store.set_rename_model(model.as_deref()), cx);
        }),
        colors,
        cx,
    );
    let effort = workspace.rename_effort.clone();
    let effort_options =
        rename_effort_options(rename_agent.as_deref(), model.as_deref(), effort.as_deref());
    let effort_title = title_of(&effort_options, &effort);
    let effort_items = view.choices(
        effort_options,
        &effort,
        Rc::new(|effort: Option<String>, cx: &mut App| {
            write_store(|store| store.set_rename_effort(effort.as_deref()), cx);
        }),
        colors,
        cx,
    );
    let one_shot = rename_agent
        .as_deref()
        .and_then(agent)
        .map(|it| &it.one_shot);
    vec![
        agent_row,
        labelled_row(
            "agents-rename-model",
            t!("agents-rename-model"),
            Some(t!("agents-rename-model-info").into()),
            vec![
                view.pop_up(
                    "agents-rename-model",
                    t!("agents-rename-model"),
                    model_title,
                    one_shot.is_some(),
                    model_items,
                    colors,
                    cx,
                ),
                glyph_slot(),
            ],
            colors,
        ),
        labelled_row(
            "agents-rename-effort",
            t!("agents-rename-effort"),
            Some(t!("agents-rename-effort-info").into()),
            vec![
                view.pop_up(
                    "agents-rename-effort",
                    t!("agents-rename-effort"),
                    effort_title,
                    one_shot.is_some_and(|it| it.takes_effort()),
                    effort_items,
                    colors,
                    cx,
                ),
                glyph_slot(),
            ],
            colors,
        ),
    ]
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
