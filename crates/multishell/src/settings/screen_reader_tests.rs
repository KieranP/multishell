//! What a screen reader is given of the Settings window.

use gpui::{Focusable, TestAppContext};
use multishell_core::model::settings::{ProjectAction, ProjectSettings};
use multishell_ui::nodes_for_test::{SpokenNode, SpokenNodes};
use tempfile::TempDir;

use super::location::{SettingsLocation, SettingsPage, SettingsScope, SettingsSection};
use super::shared_settings_tests::{page, project, scratch};
use super::window::SettingsView;
use crate::workspace_state::change_project_settings;

const NO_FILE: &str = "{}";
const FILE: &str = r#"{
    "postCreateHook": "npm ci",
    "actions": [{ "name": "serve", "command": "npm start" }],
    "opensTerminalOnSelect": true
}"#;

fn set(scratch: &mut (TempDir, TestAppContext), change: impl FnOnce(&mut ProjectSettings)) {
    scratch
        .1
        .update(|cx| change_project_settings(&project(), change, cx));
}

fn one<'a>(nodes: &'a SpokenNodes, role: &str, label: &str) -> &'a SpokenNode {
    let found: Vec<_> = nodes
        .labelled(label)
        .into_iter()
        .filter(|node| node.role == role)
        .collect();
    assert_eq!(found.len(), 1, "{role} {label}");
    found[0]
}

#[test]
fn every_control_of_every_page_has_a_name_and_every_pop_up_a_value() {
    let mut scratch = scratch();
    set(&mut scratch, |settings| {
        settings.actions = vec![ProjectAction::new("lint", "make lint")];
        settings.branch_prefix = Some("kp/".to_owned());
        settings.opens_terminal_on_select = Some(true);
        settings.preferred_agent_id = Some("claude".to_owned());
        settings.agent_flags = Some("--fast".to_owned());
    });
    let page = page(&mut scratch, SettingsSection::General, FILE);
    for scope in [
        SettingsScope::AllProjects,
        SettingsScope::Project(project()),
    ] {
        for section in SettingsPage::pages(&scope)
            .iter()
            .flat_map(|page| page.sections(&scope))
        {
            let location = SettingsLocation {
                scope: scope.clone(),
                section: *section,
            };
            page.cx.update(|window, cx| {
                let view = window.root::<SettingsView>().flatten().unwrap();
                view.update(cx, |view, cx| view.show(location, cx));
            });
            let nodes = SpokenNodes::of(page.cx);
            for role in [
                "Button",
                "ComboBox",
                "Switch",
                "Slider",
                "TextInput",
                "MultilineTextInput",
            ] {
                assert!(
                    nodes.labels(role).iter().all(|label| !label.is_empty()),
                    "{role} on {section:?}"
                );
            }
            assert!(
                nodes
                    .values("ComboBox")
                    .iter()
                    .all(|value| !value.is_empty()),
                "{section:?}"
            );
        }
    }
}

#[test]
fn a_table_reads_its_headings_and_each_rows_name_value_and_help() {
    let mut scratch = scratch();
    let page = page(&mut scratch, SettingsSection::Terminal, NO_FILE);

    let nodes = SpokenNodes::of(page.cx);

    let headings = nodes.labels("Heading");
    assert!(headings.contains(&"Open a terminal"), "{headings:?}");
    assert!(headings.contains(&"Global"), "{headings:?}");
    let name = "When a worktree is selected";
    assert!(
        nodes.values("Label").contains(&name),
        "{:?}",
        nodes.values("Label")
    );
    let help: Vec<_> = nodes
        .labelled("More Info")
        .iter()
        .map(|info| info.description.clone())
        .collect();
    assert!(!help.is_empty() && help.iter().all(|it| !it.is_empty()));
    let followed = nodes.labelled("On");
    assert!(
        followed
            .iter()
            .all(|it| it.description.contains("Terminal"))
    );
    assert!(!followed.is_empty());
}

#[test]
fn a_control_that_opens_a_bubble_takes_a_screen_readers_press() {
    let mut scratch = scratch();
    let page = page(&mut scratch, SettingsSection::Terminal, NO_FILE);

    let nodes = SpokenNodes::of(page.cx);

    for info in nodes.labelled("More Info") {
        assert_eq!(info.actions, ["Click"]);
    }
}

#[test]
fn a_text_field_is_named_for_its_row_and_its_prompt_is_no_name() {
    let mut scratch = scratch();
    set(&mut scratch, |settings| {
        settings.branch_prefix = Some(String::new());
    });
    let page = page(&mut scratch, SettingsSection::Worktrees, NO_FILE);

    let nodes = SpokenNodes::of(page.cx);

    assert_eq!(one(&nodes, "TextInput", "Branch prefix").value, "");
    assert!(
        nodes
            .labelled("None")
            .iter()
            .all(|it| it.role != "TextInput")
    );
}

#[test]
fn the_sidebar_says_whose_settings_it_shows_and_the_page_open() {
    let mut scratch = scratch();
    let page = page(&mut scratch, SettingsSection::HooksDelete, NO_FILE);

    let nodes = SpokenNodes::of(page.cx);

    assert_eq!(one(&nodes, "ComboBox", "Show settings for").value, "acme");
    let rows = nodes.labels("Button");
    for row in ["General", "Hooks", "Delete, selected"] {
        assert!(rows.contains(&row), "{row} in {rows:?}");
    }
}

#[test]
fn an_icon_and_a_tint_say_which_is_chosen() {
    let mut scratch = scratch();
    set(&mut scratch, |settings| {
        settings.pick_icon_tint(Some(1), None);
    });
    let mut page = page(&mut scratch, SettingsSection::General, NO_FILE);
    let field = SpokenNodes::of(page.cx);
    assert_eq!(one(&field, "ComboBox", "Icon").value, "Folder");
    page.click("project-icon-field");

    let nodes = SpokenNodes::of(page.cx);

    let chosen: Vec<_> = nodes
        .labels("Button")
        .into_iter()
        .filter(|label| label.ends_with(", selected"))
        .collect();
    assert_eq!(
        chosen,
        ["General, selected", "Red, selected", "folder, selected"]
    );
}

#[test]
fn the_icon_the_arrows_reach_is_announced() {
    let mut scratch = scratch();
    let mut page = page(&mut scratch, SettingsSection::General, NO_FILE);
    page.click("project-icon-field");
    let opened = SpokenNodes::of(page.cx);
    assert!(opened.values("Label").contains(&"folder, selected"));

    page.cx.simulate_keystrokes("right");

    let walked = SpokenNodes::of(page.cx);
    assert!(walked.values("Label").contains(&"folder.fill"));
}

#[test]
fn a_search_with_no_matches_says_so_and_what_to_try() {
    let mut scratch = scratch();
    let page = page(&mut scratch, SettingsSection::General, NO_FILE);
    page.cx.update(|window, cx| {
        let view = window.root::<SettingsView>().flatten().unwrap();
        let search = view.read(cx).search_field().clone();
        window.focus(&search.focus_handle(cx), cx);
    });
    page.cx.simulate_input("zebra");
    page.cx.run_until_parked();

    let nodes = SpokenNodes::of(page.cx);

    let said = nodes.values("Label");
    for line in [
        "No Results for \u{201C}zebra\u{201D}",
        "Check the spelling or try a new search.",
    ] {
        assert!(said.contains(&line), "{line} in {said:?}");
    }
}

#[test]
fn the_scope_card_names_the_project_alone_though_another_has_the_name() {
    let mut scratch = scratch();
    scratch.1.update(|cx| {
        crate::workspace_state::change(cx, |store| {
            store.add_project(std::path::Path::new("/work/acme"), None);
        });
    });
    let page = page(&mut scratch, SettingsSection::General, NO_FILE);

    let nodes = SpokenNodes::of(page.cx);

    assert_eq!(one(&nodes, "ComboBox", "Show settings for").value, "acme");
}

#[test]
fn an_action_can_be_moved_without_the_pointer() {
    let mut scratch = scratch();
    set(&mut scratch, |settings| {
        settings.actions = vec![
            ProjectAction::new("lint", "make lint"),
            ProjectAction::new("serve", "npm start"),
        ];
    });
    let page = page(&mut scratch, SettingsSection::Actions, NO_FILE);

    let nodes = SpokenNodes::of(page.cx);

    for label in ["Move Up", "Move Down"] {
        let moves = nodes.labelled(label);
        assert_eq!(moves.len(), 2, "{label}");
        assert!(moves.iter().all(|it| it.actions == ["Click"]));
    }
}

#[test]
fn an_actions_keys_are_read_with_what_a_press_on_them_does() {
    let mut scratch = scratch();
    set(&mut scratch, |settings| {
        settings.actions = vec![ProjectAction::new("lint", "make lint")];
    });
    let mut page = page(&mut scratch, SettingsSection::Actions, NO_FILE);

    let row = SpokenNodes::of(page.cx);
    assert_eq!(one(&row, "Button", "Set keys for lint").value, "");

    let keys = page.cx.update(|_, cx| {
        let workspace = crate::workspace_state::saved_workspace(cx).unwrap();
        workspace.project(&project()).unwrap().settings.actions[0].row
    });
    let start: &'static str = Box::leak(format!("action-keys-{keys}").into_boxed_str());
    page.click(start);

    let recording = SpokenNodes::of(page.cx);
    assert!(recording.values("Label").contains(&"Type shortcut"));
}
