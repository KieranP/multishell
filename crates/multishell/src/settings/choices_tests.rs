//! What the pages show of a choice that is missing, set elsewhere or waiting
//! for an agent.

use gpui::{Modifiers, TestAppContext, VisualTestContext};
use multishell_core::model::settings::ProjectSettings;
use multishell_core::store::WorkspaceStore;
use multishell_daemon::HostAgents;
use multishell_ui::nodes_for_test::{SpokenNode, SpokenNodes};
use tempfile::TempDir;

use super::location::{SettingsLocation, SettingsScope, SettingsSection};
use super::shared_settings_tests::{open, project, scratch};
use crate::agent_launch::hear_agents_for_test;
use crate::workspace_state::{change, change_project_settings, saved_workspace};

type Scratch = (TempDir, TestAppContext);

fn set_global(scratch: &mut Scratch, change_store: impl FnOnce(&mut WorkspaceStore)) {
    scratch.1.update(|cx| change(cx, change_store));
}

fn set_own(scratch: &mut Scratch, change: impl FnOnce(&mut ProjectSettings)) {
    scratch
        .1
        .update(|cx| change_project_settings(&project(), change, cx));
}

fn install(scratch: &mut Scratch, agents: &[&str]) {
    let agents = HostAgents {
        shell: "/bin/zsh".into(),
        installed: agents.iter().map(|it| (*it).to_owned()).collect(),
        fallback_reason: None,
    };
    scratch
        .1
        .update(|cx| hear_agents_for_test(None, agents, cx));
}

fn page_of(
    scope: SettingsScope,
    section: SettingsSection,
    scratch: &mut Scratch,
) -> &mut VisualTestContext {
    open(&mut scratch.1, SettingsLocation { scope, section }).1
}

fn app_page(section: SettingsSection, scratch: &mut Scratch) -> &mut VisualTestContext {
    page_of(SettingsScope::AllProjects, section, scratch)
}

fn project_page(section: SettingsSection, scratch: &mut Scratch) -> &mut VisualTestContext {
    page_of(SettingsScope::Project(project()), section, scratch)
}

fn node(role: &str, label: &str, cx: &mut VisualTestContext) -> SpokenNode {
    let nodes = SpokenNodes::of(cx);
    let mut found = nodes.labelled(label);
    found.retain(|it| it.role == role);
    assert_eq!(found.len(), 1, "{role} {label}");
    found[0].clone()
}

fn can_press(node: &SpokenNode) -> bool {
    node.actions.iter().any(|it| it == "Click")
}

#[test]
fn a_switch_waiting_for_an_agent_keeps_its_stored_position_and_takes_no_press() {
    let mut scratch = scratch();
    set_global(&mut scratch, |store| {
        store.set_auto_starts_agent(true);
        store.set_sends_conflicts_to_preferred_agent(true);
    });
    for (section, label) in [
        (SettingsSection::AgentSettings, "Auto-start on tab open"),
        (
            SettingsSection::WorktreesExisting,
            "Send conflicts to the agent",
        ),
    ] {
        let cx = app_page(section, &mut scratch);
        let switch = node("Switch", label, cx);
        assert_eq!(switch.toggled, "True", "{label}");
        assert!(!can_press(&switch), "{label}");
    }
}

#[test]
fn a_project_with_no_agent_still_changes_its_own_auto_start_but_not_where_conflicts_go() {
    let mut scratch = scratch();
    set_own(&mut scratch, |settings| {
        settings.auto_starts_agent = Some(true);
        settings.sends_conflicts_to_preferred_agent = Some(true);
    });

    let cx = project_page(SettingsSection::Agents, &mut scratch);
    let auto_start = node("Switch", "Auto-start on tab open", cx);
    assert_eq!(auto_start.toggled, "True");
    assert!(can_press(&auto_start));

    let cx = project_page(SettingsSection::Worktrees, &mut scratch);
    let conflicts = node("Switch", "Send conflicts to the agent", cx);
    assert_eq!(conflicts.toggled, "True");
    assert!(!can_press(&conflicts));
}

#[test]
fn the_flags_field_takes_no_typing_until_an_agent_is_chosen() {
    let mut scratch = scratch();
    let (_, cx) = open(
        &mut scratch.1,
        SettingsLocation {
            scope: SettingsScope::AllProjects,
            section: SettingsSection::AgentSettings,
        },
    );
    let click_and_type = |selector: &'static str, cx: &mut VisualTestContext| {
        let field = cx.debug_bounds(selector).unwrap();
        cx.simulate_click(field.center(), Modifiers::none());
        cx.simulate_input("--fast");
        node("TextInput", "CLI flags", cx).value
    };
    assert_eq!(click_and_type("agents-flags-box", cx), "");

    cx.update(|window, cx| {
        change(cx, |store| store.set_preferred_agent(Some("claude")));
        window.refresh();
    });
    cx.run_until_parked();
    assert_eq!(click_and_type("agents-flags-0-box", cx), "--fast");
    let flags = cx.update(|_, cx| saved_workspace(cx).unwrap().agent_flags.clone());
    assert_eq!(flags.get("claude").map(String::as_str), Some("--fast"));
}

#[test]
fn the_flags_a_project_follows_lead_to_agent_settings_only_where_that_page_edits_them() {
    let mut scratch = scratch();
    let mut leads = |global: Option<&str>, own: Option<&str>| {
        set_global(&mut scratch, |store| store.set_preferred_agent(global));
        let own = own.map(str::to_owned);
        set_own(&mut scratch, |settings| settings.preferred_agent_id = own);
        let cx = project_page(SettingsSection::Agents, &mut scratch);
        cx.debug_bounds("project-flags-open-global").is_some()
    };
    assert!(leads(Some("claude"), None));
    assert!(leads(Some("claude"), Some("claude")));
    assert!(!leads(Some("claude"), Some("codex")));
    assert!(!leads(None, Some("codex")));
    assert!(!leads(None, None));
}

#[test]
fn each_agent_pop_up_lists_what_is_installed_and_the_chosen_one_where_it_is_missing() {
    let mut scratch = scratch();
    set_global(&mut scratch, |store| {
        store.set_preferred_agent(Some("codex"));
        store.set_rename_agent(Some("gemini"));
    });
    install(&mut scratch, &["claude"]);
    let location = SettingsLocation {
        scope: SettingsScope::AllProjects,
        section: SettingsSection::AgentSettings,
    };
    let (view, cx) = open(&mut scratch.1, location);
    let mut listed = |pop_up: &'static str| {
        view.update(cx, |view, cx| view.toggle_menu(pop_up.into(), cx));
        let nodes = SpokenNodes::of(cx);
        let labels = nodes.labels("MenuItemCheckBox");
        labels.into_iter().map(str::to_owned).collect::<Vec<_>>()
    };

    assert_eq!(
        listed("agents-preferred-agent"),
        [
            "Claude Code",
            "Codex (not installed)",
            "Custom command\u{2026}",
            "None"
        ]
    );
    assert_eq!(
        listed("agents-rename-agent"),
        [
            "Claude Code",
            "Gemini CLI (not installed)",
            "The project's agent"
        ]
    );
}

#[test]
fn a_saved_word_for_no_agent_reads_none_and_greys_auto_start() {
    let mut scratch = scratch();
    set_global(&mut scratch, |store| {
        store.set_preferred_agent(Some("none"))
    });

    let cx = app_page(SettingsSection::AgentSettings, &mut scratch);

    assert_eq!(node("ComboBox", "Preferred agent", cx).value, "None");
    let auto_start = node("Switch", "Auto-start on tab open", cx);
    assert!(!can_press(&auto_start));
}

#[test]
fn a_long_global_value_takes_two_lines_and_is_spoken_whole() {
    let long = "--dangerously-skip-permissions --model claude-opus --verbose --continue";
    let height_of = |flags: &'static str| {
        let mut scratch = scratch();
        set_global(&mut scratch, |store| {
            store.set_preferred_agent(Some("claude"));
            store.set_agent_flags(flags, "claude");
        });
        let cx = project_page(SettingsSection::Agents, &mut scratch);
        assert_eq!(node("Button", flags, cx).label, flags);
        let bounds = cx.debug_bounds("project-flags-open-global").unwrap();
        bounds.size.height
    };

    assert_eq!(height_of(long), height_of("--fast") * 2.0);
}

#[test]
fn the_global_column_marks_a_missing_agent_as_its_menu_does() {
    let mut scratch = scratch();
    set_global(&mut scratch, |store| {
        store.set_preferred_agent(Some("codex"))
    });
    install(&mut scratch, &["claude"]);

    let cx = project_page(SettingsSection::Agents, &mut scratch);

    let nodes = SpokenNodes::of(cx);
    assert_eq!(nodes.labelled("Codex (not installed)").len(), 1);
}

#[test]
fn a_saved_theme_that_is_gone_is_titled_by_the_one_drawn_in_its_place() {
    let mut scratch = scratch();
    set_global(&mut scratch, |store| store.set_theme_id("gone.theme"));

    let cx = app_page(SettingsSection::Appearance, &mut scratch);

    assert_eq!(node("ComboBox", "Theme", cx).value, "Multishell Dark");
}

#[test]
fn an_effort_the_agent_no_longer_offers_is_still_the_pop_ups_title() {
    let mut scratch = scratch();
    set_global(&mut scratch, |store| {
        store.set_rename_agent(Some("claude"));
        store.set_rename_effort(Some("retired"));
    });

    let cx = app_page(SettingsSection::AgentSettings, &mut scratch);

    assert_eq!(node("ComboBox", "Rename effort", cx).value, "retired");
}
