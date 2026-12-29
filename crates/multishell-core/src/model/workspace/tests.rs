use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use multishell_test_support::random_seeds::random_seeds;
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde_json::{Value, json};

use super::test_support::{check_invariants, consistent_workspace, session_in};
use super::*;
use crate::model::settings::ProjectSettings;
use crate::model::tabs::{FileTab, PaneNode};
use crate::shared::id::PaneId;
use crate::shared::json::file_bytes;
use crate::shared::layout::SplitAxis;

fn read(json: &str) -> SavedWorkspace {
    serde_json::from_str(json).unwrap()
}

fn tab_json(id: TabId, worktree: &str, session: PaneId) -> String {
    format!(
        r#"{{ "id": "{id}", "worktreeID": "{worktree}",
             "root": {{ "terminal": {{ "_0": "{session}" }} }}, "focusedSessionID": "{session}" }}"#
    )
}

fn round_tripped(workspace: &SavedWorkspace) -> SavedWorkspace {
    serde_json::from_slice(&file_bytes(workspace).unwrap()).unwrap()
}

fn other_worktree(workspace: &SavedWorkspace, folder: &str) -> Worktree {
    let mut other = Worktree::new(
        Path::new(folder),
        workspace.projects[0].id().clone(),
        "b".to_owned(),
    );
    other.branch = Some("b".to_owned());
    other
}

#[test]
fn each_switch_is_read_from_its_own_key() {
    type Switch = (&'static str, fn(&SavedWorkspace) -> bool);
    let switches: [Switch; 9] = [
        ("autoStartAgent", |it| it.auto_starts_agent),
        ("confirmsWorktreeRemoval", |it| it.confirms_worktree_removal),
        ("deletesBranchWithWorktree", |it| {
            it.deletes_branch_with_worktree
        }),
        ("sendConflictsToPreferredAgent", |it| {
            it.sends_conflicts_to_preferred_agent
        }),
        ("showsActiveWorktreesFirst", |it| {
            it.shows_active_worktrees_first
        }),
        ("showsAllTerminals", |it| it.shows_all_terminals),
        ("showsFilesPanel", |it| it.shows_files_panel),
        ("showsIgnoredFiles", |it| it.shows_ignored_files),
        ("trashesRemovedWorktrees", |it| it.trashes_removed_worktrees),
    ];
    let default = SavedWorkspace::default();
    for (key, is_on) in switches {
        let workspace = read(&json!({ key: !is_on(&default) }).to_string());

        let flipped = switches
            .iter()
            .filter(|(_, is_on)| is_on(&workspace) != is_on(&default));
        assert_eq!(flipped.map(|it| it.0).collect::<Vec<_>>(), [key]);
    }
}

#[test]
fn every_field_is_written_under_the_key_earlier_state_files_used() {
    let workspace = SavedWorkspace {
        selected_worktree_id: Some(WorktreeId::new("/repos/demo")),
        preferred_agent_id: Some("codex".to_owned()),
        preferred_shell_id: Some("/bin/zsh".to_owned()),
        preferred_editor_id: Some("zed".to_owned()),
        rename_agent_id: Some("claude".to_owned()),
        rename_model: Some("haiku".to_owned()),
        rename_effort: Some("low".to_owned()),
        ..SavedWorkspace::default()
    };

    let written = serde_json::to_value(&workspace).unwrap();
    let mut keys: Vec<&str> = written
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();

    assert_eq!(
        keys,
        [
            "agentFlags",
            "allChangesTabs",
            "appearance",
            "autoStartAgent",
            "autoStartAgentOnCreate",
            "changeScope",
            "confirmsWorktreeRemoval",
            "customAgentCommand",
            "customEditorCommand",
            "customShellPath",
            "defaultShell",
            "deletesBranchWithWorktree",
            "diffAlgorithm",
            "fileTabLayout",
            "fileTabRendering",
            "fileTabs",
            "filesPanelMode",
            "focusedGroupByWorktree",
            "gitStatusIndicator",
            "hiddenWorktrees",
            "hookTimeoutSeconds",
            "notifications",
            "opensTerminalOnCreate",
            "opensTerminalOnSelect",
            "portBlockSize",
            "portBlockStart",
            "portBlocks",
            "preferredAgentID",
            "preferredEditorID",
            "projects",
            "renameAgentID",
            "renameEffort",
            "renameModel",
            "selectedWorktreeID",
            "sendConflictsToPreferredAgent",
            "sessions",
            "shortcuts",
            "showsActiveWorktreesFirst",
            "showsAllTerminals",
            "showsFilesPanel",
            "showsIgnoredFiles",
            "tabGroups",
            "tabs",
            "trashesRemovedWorktrees",
            "worktreeDefaults",
            "worktreeNames",
            "worktreeSortOrder",
            "worktrees",
        ]
    );
    assert_eq!(round_tripped(&workspace), workspace);
}

#[test]
fn a_key_no_field_answers_to_does_not_fail_the_file() {
    let workspace = read(
        r#"{ "retiredSetting": "holodeck", "projects": [ { "path": "file:///repos/demo/" } ] }"#,
    );
    assert_eq!(workspace.projects[0].name(), "demo");
}

#[test]
fn an_empty_file_reads_as_a_new_workspace_with_every_default() {
    let workspace = read("{}");
    assert_eq!(workspace, SavedWorkspace::default());
    assert_eq!(round_tripped(&workspace), workspace);
    assert_eq!(workspace.preferred_agent_id, None);
    assert_eq!(workspace.custom_agent_command, "");
    assert!(workspace.agent_flags.is_empty());
    assert!(!workspace.auto_starts_agent && !workspace.auto_starts_agent_on_create);
    assert!(workspace.opens_terminal_on_select && workspace.opens_terminal_on_create);
    assert!(workspace.confirms_worktree_removal && workspace.trashes_removed_worktrees);
    assert!(
        !workspace.deletes_branch_with_worktree && !workspace.sends_conflicts_to_preferred_agent
    );
    assert!(
        workspace.shows_ignored_files
            && !workspace.shows_all_terminals
            && !workspace.shows_files_panel
    );
    assert_eq!(
        workspace.project_hook_timeout(),
        Some(Duration::from_secs(60))
    );
    assert_eq!(
        (workspace.port_block_start, workspace.port_block_size),
        (3000, 10)
    );
    assert!(workspace.port_blocks.is_empty() && workspace.custom_worktree_names.is_empty());
}

#[test]
fn a_choice_a_newer_build_wrote_is_kept_as_text() {
    let workspace = read(
        r#"{ "renameAgentID": "future-agent", "renameModel": "m-9", "renameEffort": "ludicrous",
             "defaultShell": "/opt/homebrew/bin/fish", "preferredEditorID": "future-editor" }"#,
    );
    assert_eq!(workspace.rename_agent_id.as_deref(), Some("future-agent"));
    assert_eq!(workspace.rename_model.as_deref(), Some("m-9"));
    assert_eq!(workspace.rename_effort.as_deref(), Some("ludicrous"));
    assert_eq!(
        workspace.preferred_shell_id.as_deref(),
        Some("/opt/homebrew/bin/fish")
    );
    assert_eq!(
        workspace.preferred_editor_id.as_deref(),
        Some("future-editor")
    );
}

#[test]
fn a_workspace_from_before_auto_start_was_split_says_the_same_about_creation() {
    assert!(read(r#"{ "autoStartAgent": true }"#).auto_starts_agent_on_create);
    let split = read(r#"{ "autoStartAgent": true, "autoStartAgentOnCreate": false }"#);
    assert!(split.auto_starts_agent && !split.auto_starts_agent_on_create);
}

#[test]
fn a_workspace_from_before_open_on_create_was_split_keeps_what_selecting_said() {
    assert!(!read(r#"{ "opensTerminalOnSelect": false }"#).opens_terminal_on_create);
    assert!(
        read(r#"{ "opensTerminalOnSelect": false, "opensTerminalOnCreate": true }"#)
            .opens_terminal_on_create
    );
}

#[test]
fn a_zero_hook_timeout_is_no_limit() {
    assert_eq!(
        read(r#"{ "hookTimeoutSeconds": 0 }"#).project_hook_timeout(),
        None
    );
    assert_eq!(
        read(r#"{ "hookTimeoutSeconds": -5 }"#).project_hook_timeout(),
        None
    );
}

#[test]
fn a_wrong_type_on_a_strict_field_fails_the_file() {
    for json in [
        r#"{ "projects": [ { "path": 3 } ] }"#,
        r#"{ "autoStartAgent": "yes" }"#,
        r#"{ "worktreeNames": [] }"#,
        r#"{ "appearance": 3 }"#,
        r#"{ "selectedWorktreeID": 3 }"#,
    ] {
        assert!(
            serde_json::from_str::<SavedWorkspace>(json).is_err(),
            "{json}"
        );
    }
}

#[test]
fn port_settings_outside_their_ranges_are_brought_inside_on_load() {
    let low = read(r#"{ "portBlockStart": 22, "portBlockSize": -4 }"#);
    let high = read(r#"{ "portBlockStart": 99999, "portBlockSize": 99999999999 }"#);
    assert_eq!((low.port_block_start, low.port_block_size), (1024, 1));
    assert_eq!(
        (high.port_block_start, high.port_block_size),
        (65_535, 64_512)
    );
}

#[test]
fn port_values_of_the_wrong_shape_cost_themselves_not_the_file() {
    let workspace =
        read(r#"{ "portBlockStart": "3000", "portBlockSize": 2.5, "portBlocks": { "/w": 1e19 } }"#);
    assert_eq!(
        (workspace.port_block_start, workspace.port_block_size),
        (3000, 10)
    );
    assert!(workspace.port_blocks.is_empty());
    let mixed = read(r#"{ "portBlocks": { "/a": 0, "/b": 1, "/c": 1e19, "/d": "2" } }"#);
    assert_eq!(
        mixed.port_blocks,
        BTreeMap::from([(WorktreeId::new("/a"), 0), (WorktreeId::new("/b"), 1)])
    );
    assert!(read(r#"{ "portBlocks": [1] }"#).port_blocks.is_empty());
}

#[test]
fn custom_names_and_hidden_worktrees_read_back_and_a_malformed_hidden_list_costs_only_itself() {
    let named = read(
        r#"{ "worktreeNames": { "/repos/demo": "Checkout flow" }, "hiddenWorktrees": ["/repos/spike"] }"#,
    );
    assert_eq!(
        named.custom_worktree_names,
        BTreeMap::from([(WorktreeId::new("/repos/demo"), "Checkout flow".to_owned())])
    );
    assert_eq!(
        named.hidden_worktree_ids,
        BTreeSet::from([WorktreeId::new("/repos/spike")])
    );
    let malformed = read(
        r#"{ "hiddenWorktrees": "/repos/spike", "projects": [ { "path": "file:///repos/demo/" } ] }"#,
    );
    assert!(malformed.hidden_worktree_ids.is_empty());
    assert_eq!(malformed.projects.len(), 1);
}

#[test]
fn each_setting_reads_as_its_type_and_one_a_newer_build_named_costs_only_itself() {
    let workspace = read(
        r#"{ "appearance": { "themeID": "multishell.light", "uiFontSize": 16 }, "diffAlgorithm": "patience",
             "worktreeSortOrder": "byMood", "notifications": { "done": true } }"#,
    );
    assert_eq!(workspace.appearance.theme_id, "multishell.light");
    assert_eq!(workspace.appearance.ui_font_size, 16.0);
    assert_eq!(workspace.diff_algorithm, DiffAlgorithm::Patience);
    assert_eq!(workspace.worktree_sort_order, WorktreeSortOrder::default());

    let written = serde_json::to_value(&workspace).unwrap();
    assert_eq!(written["diffAlgorithm"], "patience");
    assert_eq!(
        written["notifications"],
        json!({ "attention": false, "error": false, "done": true })
    );
    assert_eq!(
        written["fileTabLayout"], "unified",
        "a default is written too"
    );
}

#[test]
fn an_appearance_or_worktree_default_of_the_wrong_type_fails_the_file() {
    for json in [r#"{ "appearance": 3 }"#, r#"{ "worktreeDefaults": "x" }"#] {
        assert!(
            serde_json::from_str::<SavedWorkspace>(json).is_err(),
            "{json}"
        );
    }
    assert_eq!(
        read(r#"{ "appearance": null }"#).appearance,
        SavedAppearance::default()
    );
}

#[test]
fn a_saved_layout_is_written_under_the_group_keys_and_comes_back_exactly() {
    let (workspace, _) = consistent_workspace();
    let text = String::from_utf8(file_bytes(&workspace).unwrap()).unwrap();
    assert!(text.contains("tabGroups") && text.contains("focusedGroupByWorktree"));
    assert!(
        !text.contains("activeTabByWorktree"),
        "the old key is read, never written"
    );

    let mut reloaded = round_tripped(&workspace);
    reloaded.repair();
    assert_eq!(reloaded, workspace);
}

#[test]
fn a_file_from_before_groups_shows_the_tab_it_said_was_active() {
    let (first, second) = (TabId::new(), TabId::new());
    let (a, b) = (PaneId::new(), PaneId::new());
    let mut workspace = read(&format!(
        r#"{{ "projects": [ {{ "path": "file:///repos/demo/" }} ],
             "worktrees": [ {{ "path": "file:///repos/demo/", "projectID": "/repos/demo", "head": "a" }} ],
             "sessions": [
               {{ "id": "{a}", "worktreeID": "/repos/demo", "workingDirectory": "file:///repos/demo/", "title": "" }},
               {{ "id": "{b}", "worktreeID": "/repos/demo", "workingDirectory": "file:///repos/demo/", "title": "" }} ],
             "tabs": [ {}, {} ],
             "activeTabByWorktree": {{ "/repos/demo": "{second}" }} }}"#,
        tab_json(first, "/repos/demo", a),
        tab_json(second, "/repos/demo", b),
    ));
    workspace.repair();

    check_invariants(&workspace, "groupless file");
    assert_eq!(workspace.tab_groups.len(), 1);
    assert_eq!(workspace.tab_groups[0].tab_order, [first, second]);
    assert_eq!(
        workspace
            .active_tab(&WorktreeId::new("/repos/demo"))
            .map(|it| it.id),
        Some(second)
    );
}

#[test]
fn an_all_changes_tab_is_read_back_from_its_own_key_and_a_broken_one_costs_itself() {
    assert!(read(r#"{ "projects": [] }"#).all_changes_tabs.is_empty());
    let workspace = read(
        r#"{ "allChangesTabs": [ { "id": "6B1F1E52-6C2A-4F3B-9D47-1A0B2C3D4E5F", "worktreeID": "/repos/demo" }, { "worktreeID": 7 } ] }"#,
    );
    let worktrees: Vec<&WorktreeId> = workspace
        .all_changes_tabs
        .iter()
        .map(|it| &it.worktree_id)
        .collect();
    assert_eq!(worktrees, [&WorktreeId::new("/repos/demo")]);
}

#[test]
fn a_worktree_with_an_unreadable_date_keeps_its_row_and_its_neighbours() {
    let workspace = read(
        r#"{ "projects": [ { "path": "file:///repos/demo/" } ],
             "worktrees": [
               { "path": "file:///repos/demo/", "projectID": "/repos/demo", "head": "a", "createdAt": "nonsense" },
               { "path": "file:///repos/demo-feat/", "projectID": "/repos/demo", "head": "b", "createdAt": 1000 } ] }"#,
    );
    assert_eq!(workspace.worktrees.len(), 2);
    assert_eq!(workspace.worktrees[0].created_at, None);
    assert!(workspace.worktrees[1].created_at.is_some());
}

#[test]
fn a_consistent_workspace_is_left_alone() {
    let (workspace, _) = consistent_workspace();
    let mut repaired = workspace.clone();
    repaired.repair();
    assert_eq!(repaired, workspace);
}

#[test]
fn worktrees_of_a_missing_project_go_with_their_tabs_and_groups() {
    let (mut workspace, _) = consistent_workspace();
    let stray = Worktree::new(
        Path::new("/repos/x"),
        ProjectId::new("/repos/gone"),
        "b".to_owned(),
    );
    let session = TerminalSession::new(
        stray.id().clone(),
        stray.folder().to_path_buf(),
        "sh".to_owned(),
    );
    let group = TabGroup::new(stray.id().clone());
    workspace.tabs.push(TerminalTab::with_session(
        stray.id().clone(),
        group.id,
        session.id,
    ));
    workspace.worktrees.push(stray);
    workspace.sessions.push(session);
    workspace.tab_groups.push(group);

    workspace.repair();

    assert_eq!(workspace.worktrees.len(), 1);
    assert_eq!(
        (
            workspace.tabs.len(),
            workspace.sessions.len(),
            workspace.tab_groups.len()
        ),
        (1, 1, 1)
    );
}

#[test]
fn a_session_no_tab_owns_is_dropped() {
    let (mut workspace, tab) = consistent_workspace();
    workspace.sessions.push(session_in(&workspace));
    workspace.repair();
    let ids: Vec<PaneId> = workspace.sessions.iter().map(|it| it.id).collect();
    assert_eq!(ids, [tab.focused_session_id]);
}

#[test]
fn a_pane_whose_session_is_missing_collapses_and_the_tab_survives() {
    let (mut workspace, tab) = consistent_workspace();
    let ghost = PaneId::new();
    workspace.tabs[0].root = PaneNode::split(
        SplitAxis::Horizontal,
        vec![
            PaneNode::Terminal(tab.focused_session_id),
            PaneNode::Terminal(ghost),
        ],
    );
    workspace.tabs[0].focused_session_id = ghost;

    workspace.repair();

    assert_eq!(
        workspace.tabs[0].root,
        PaneNode::Terminal(tab.focused_session_id)
    );
    assert_eq!(workspace.tabs[0].focused_session_id, tab.focused_session_id);
}

#[test]
fn a_tab_with_no_live_sessions_is_removed_and_its_group_shows_the_tab_left() {
    let (mut workspace, tab) = consistent_workspace();
    let empty = TerminalTab::with_session(tab.worktree_id.clone(), tab.group_id, PaneId::new());
    workspace.tab_groups[0].shown_tab_id = Some(empty.id);
    workspace.tab_groups[0].tab_order.push(empty.id);
    workspace.tabs.push(empty);

    workspace.repair();

    assert_eq!(
        workspace.tabs.iter().map(|it| it.id).collect::<Vec<_>>(),
        [tab.id]
    );
    assert_eq!(workspace.tab_groups[0].shown_tab_id, Some(tab.id));
}

#[test]
fn a_focused_group_naming_another_worktrees_group_is_corrected() {
    let (mut workspace, tab) = consistent_workspace();
    let other = other_worktree(&workspace, "/repos/demo-b");
    workspace
        .focused_group_by_worktree
        .insert(other.id().clone(), tab.group_id);
    let other_id = other.id().clone();
    workspace.worktrees.push(other);

    workspace.repair();

    assert_eq!(workspace.focused_group_by_worktree.get(&other_id), None);
    assert_eq!(
        workspace.active_tab(&tab.worktree_id).map(|it| it.id),
        Some(tab.id)
    );
}

#[test]
fn a_name_for_a_missing_worktree_goes_and_a_blank_one_with_it() {
    let (mut workspace, tab) = consistent_workspace();
    let other = other_worktree(&workspace, "/repos/demo-b");
    workspace.custom_worktree_names = BTreeMap::from([
        (tab.worktree_id.clone(), "Checkout".to_owned()),
        (other.id().clone(), " \n ".to_owned()),
        (WorktreeId::new("/repos/nowhere"), "Ghost".to_owned()),
    ]);
    workspace.worktrees.push(other);
    workspace.hidden_worktree_ids =
        BTreeSet::from([tab.worktree_id.clone(), WorktreeId::new("/repos/nowhere")]);

    workspace.repair();

    assert_eq!(
        workspace.custom_worktree_names,
        BTreeMap::from([(tab.worktree_id.clone(), "Checkout".to_owned())])
    );
    assert_eq!(
        workspace.hidden_worktree_ids,
        BTreeSet::from([tab.worktree_id])
    );
}

#[test]
fn a_name_of_zero_width_spaces_alone_is_a_blank_one() {
    let (mut workspace, tab) = consistent_workspace();
    workspace.custom_worktree_names =
        BTreeMap::from([(tab.worktree_id, "\u{200b} \u{200b}".to_owned())]);

    workspace.repair();

    assert_eq!(workspace.custom_worktree_names, BTreeMap::new());
}

#[test]
fn a_session_said_to_be_in_another_worktree_than_its_tab_is_put_back_with_its_directory() {
    let (mut workspace, tab) = consistent_workspace();
    workspace.sessions[0].worktree_id = WorktreeId::new("/repos/nowhere");
    workspace.sessions[0].working_directory = PathBuf::from("/repos/nowhere");

    workspace.repair();

    assert_eq!(workspace.sessions.len(), 1);
    assert_eq!(workspace.sessions[0].worktree_id, tab.worktree_id);
    assert_eq!(
        workspace.sessions[0].working_directory,
        PathBuf::from("/repos/demo")
    );
}

#[test]
fn tabs_that_name_no_group_are_gathered_into_one_which_shows_the_first() {
    let (mut workspace, tab) = consistent_workspace();
    let second = session_in(&workspace);
    workspace.tabs.push(TerminalTab::with_session(
        tab.worktree_id.clone(),
        GroupId::unassigned(),
        second.id,
    ));
    workspace.sessions.push(second);
    for tab in &mut workspace.tabs {
        tab.group_id = GroupId::unassigned();
    }
    workspace.tab_groups.clear();
    workspace.focused_group_by_worktree.clear();

    workspace.repair();

    check_invariants(&workspace, "ungrouped tabs");
    assert_eq!(workspace.tab_groups.len(), 1);
    assert_eq!(
        workspace.active_tab(&tab.worktree_id).map(|it| it.id),
        Some(tab.id)
    );
}

#[test]
fn a_group_left_with_no_tabs_goes_and_the_focus_moves_on() {
    let (mut workspace, tab) = consistent_workspace();
    let mut second = TabGroup::new(tab.worktree_id.clone());
    let doomed = TerminalTab::with_session(tab.worktree_id.clone(), second.id, PaneId::new());
    second.shown_tab_id = Some(doomed.id);
    workspace
        .focused_group_by_worktree
        .insert(tab.worktree_id.clone(), second.id);
    workspace.tab_groups.push(second);
    workspace.tabs.push(doomed);

    workspace.repair();

    check_invariants(&workspace, "emptied group");
    assert_eq!(
        workspace
            .tab_groups
            .iter()
            .map(|it| it.id)
            .collect::<Vec<_>>(),
        [tab.group_id]
    );
    assert_eq!(
        workspace.active_tab(&tab.worktree_id).map(|it| it.id),
        Some(tab.id)
    );
}

#[test]
fn a_group_showing_another_groups_tab_is_corrected() {
    let (mut workspace, tab) = consistent_workspace();
    let other = session_in(&workspace);
    let mut second = TabGroup::new(tab.worktree_id.clone());
    let its_own = TerminalTab::with_session(tab.worktree_id.clone(), second.id, other.id);
    second.shown_tab_id = Some(tab.id);
    workspace.sessions.push(other);
    workspace.tab_groups.push(second);
    workspace.tabs.push(its_own.clone());

    workspace.repair();

    check_invariants(&workspace, "group showing a foreign tab");
    assert_eq!(workspace.tab_groups[1].shown_tab_id, Some(its_own.id));
}

#[test]
fn groups_whose_widths_sum_past_a_number_are_given_equal_shares() {
    let (mut workspace, tab) = consistent_workspace();
    let other = session_in(&workspace);
    let mut second = TabGroup::new(tab.worktree_id.clone());
    second.weight = 1e308;
    workspace.tab_groups[0].weight = 1e308;
    workspace.tabs.push(TerminalTab::with_session(
        tab.worktree_id,
        second.id,
        other.id,
    ));
    workspace.sessions.push(other);
    workspace.tab_groups.push(second);

    workspace.repair();

    assert_eq!(
        workspace
            .tab_groups
            .iter()
            .map(|it| it.weight)
            .collect::<Vec<_>>(),
        [1.0, 1.0]
    );
}

#[test]
fn a_session_in_two_tabs_stays_in_the_first_only_and_a_repeat_in_one_tree_keeps_its_first_pane() {
    let (mut workspace, tab) = consistent_workspace();
    let shared = tab.focused_session_id;
    let own = session_in(&workspace);
    let twice = PaneNode::split(
        SplitAxis::Vertical,
        vec![
            PaneNode::Terminal(own.id),
            PaneNode::Terminal(shared),
            PaneNode::Terminal(own.id),
        ],
    );
    workspace.tabs.push(TerminalTab::new(
        tab.worktree_id.clone(),
        tab.group_id,
        twice,
        shared,
    ));
    workspace.sessions.push(own.clone());

    workspace.repair();

    check_invariants(&workspace, "shared session");
    let roots: Vec<&PaneNode> = workspace.tabs.iter().map(|it| &it.root).collect();
    assert_eq!(
        roots,
        [&PaneNode::Terminal(shared), &PaneNode::Terminal(own.id)]
    );
    assert_eq!(workspace.tabs[1].focused_session_id, own.id);
}

#[test]
fn a_nested_split_with_one_child_collapses_into_it_keeping_the_outer_weights() {
    let (mut workspace, tab) = consistent_workspace();
    let b = session_in(&workspace);
    let single = PaneNode::split(SplitAxis::Vertical, vec![PaneNode::Terminal(b.id)]);
    let empty = PaneNode::split(SplitAxis::Vertical, Vec::new());
    workspace.tabs[0].root = PaneNode::weighted_split(
        SplitAxis::Horizontal,
        [
            (PaneNode::Terminal(tab.focused_session_id), 3.0),
            (single, 1.0),
            (empty, 2.0),
        ],
    );
    workspace.sessions.push(b.clone());

    workspace.repair();

    assert_eq!(
        workspace.tabs[0].root,
        PaneNode::weighted_split(
            SplitAxis::Horizontal,
            [
                (PaneNode::Terminal(tab.focused_session_id), 3.0),
                (PaneNode::Terminal(b.id), 1.0)
            ]
        )
    );
}

#[test]
fn a_split_with_no_panes_at_all_is_dropped_with_its_group() {
    let (mut workspace, tab) = consistent_workspace();
    workspace.tabs[0].root = PaneNode::split(SplitAxis::Vertical, Vec::new());

    workspace.repair();

    assert!(
        workspace.tabs.is_empty()
            && workspace.sessions.is_empty()
            && workspace.tab_groups.is_empty()
    );
    assert_eq!(
        workspace.focused_group_by_worktree.get(&tab.worktree_id),
        None
    );
}

#[test]
fn a_group_holding_only_file_tabs_or_the_all_changes_tab_survives_a_relaunch() {
    let (mut workspace, tab) = consistent_workspace();
    let mut files = TabGroup::new(tab.worktree_id.clone());
    let file = FileTab::new(tab.worktree_id.clone(), files.id, "README.md".to_owned());
    files.shown_tab_id = Some(file.id);
    files.tab_order = vec![file.id];
    let mut changes = TabGroup::new(tab.worktree_id.clone());
    let all_changes = AllChangesTab::new(tab.worktree_id, changes.id);
    changes.shown_tab_id = Some(all_changes.id);
    changes.tab_order = vec![all_changes.id];
    workspace.tab_groups.extend([files, changes]);
    workspace.file_tabs = vec![file];
    workspace.all_changes_tabs = vec![all_changes];

    let mut reloaded = round_tripped(&workspace);
    reloaded.repair();

    assert_eq!(reloaded, workspace);
}

fn add_focused_second_group(worktree: &WorktreeId, workspace: &mut SavedWorkspace) {
    let session = session_in(workspace);
    let mut group = TabGroup::new(worktree.clone());
    let shell = TerminalTab::with_session(worktree.clone(), group.id, session.id);
    group.shown_tab_id = Some(shell.id);
    group.tab_order = vec![shell.id];
    workspace
        .focused_group_by_worktree
        .insert(worktree.clone(), group.id);
    workspace.sessions.push(session);
    workspace.tabs.push(shell);
    workspace.tab_groups.push(group);
}

#[test]
fn a_file_tab_whose_group_went_joins_its_worktrees_first_group() {
    let (mut workspace, tab) = consistent_workspace();
    add_focused_second_group(&tab.worktree_id, &mut workspace);
    let file = FileTab::new(tab.worktree_id.clone(), GroupId::new(), "a.txt".to_owned());
    workspace.file_tabs = vec![file.clone()];

    workspace.repair();

    assert_eq!(workspace.file_tabs[0].group_id, tab.group_id);
    assert_eq!(
        workspace.group(tab.group_id).unwrap().tab_order,
        [tab.id, file.id]
    );
}

#[test]
fn a_terminal_or_all_changes_tab_whose_group_went_joins_its_worktrees_first_group() {
    let (mut workspace, tab) = consistent_workspace();
    add_focused_second_group(&tab.worktree_id, &mut workspace);
    let session = session_in(&workspace);
    let shell = TerminalTab::with_session(tab.worktree_id.clone(), GroupId::new(), session.id);
    let all_changes = AllChangesTab::new(tab.worktree_id.clone(), GroupId::new());
    workspace.sessions.push(session);
    workspace.tabs.push(shell.clone());
    workspace.all_changes_tabs = vec![all_changes.clone()];

    workspace.repair();

    check_invariants(&workspace, "tabs of a gone group");
    assert_eq!(workspace.tab_groups.len(), 2);
    assert_eq!(
        workspace.group(tab.group_id).unwrap().tab_order,
        [tab.id, shell.id, all_changes.id]
    );
}

#[test]
fn a_file_tab_alone_in_its_worktree_gets_a_group_made_for_it() {
    let (mut workspace, _) = consistent_workspace();
    let other = other_worktree(&workspace, "/repos/demo-b");
    let file = FileTab::new(other.id().clone(), GroupId::new(), "a.txt".to_owned());
    let other_id = other.id().clone();
    workspace.worktrees.push(other);
    workspace.file_tabs = vec![file.clone()];

    workspace.repair();

    let group = workspace.groups_in(&other_id).next().unwrap();
    assert_eq!(
        (group.shown_tab_id, group.tab_order.clone()),
        (Some(file.id), vec![file.id])
    );
    assert_eq!(
        workspace.focused_group_by_worktree.get(&other_id),
        Some(&group.id)
    );
}

#[test]
fn a_file_tab_is_dropped_for_a_gone_worktree_an_escaping_path_a_taken_id_or_a_repeated_path() {
    let (mut workspace, tab) = consistent_workspace();
    let kept = FileTab::new(tab.worktree_id.clone(), tab.group_id, "a.txt".to_owned());
    let mut clash = FileTab::new(tab.worktree_id.clone(), tab.group_id, "b.txt".to_owned());
    clash.id = tab.id;
    workspace.file_tabs = vec![
        kept.clone(),
        FileTab::new(
            WorktreeId::new("/repos/gone"),
            tab.group_id,
            "a.txt".to_owned(),
        ),
        FileTab::new(tab.worktree_id.clone(), tab.group_id, "../a.txt".to_owned()),
        FileTab::new(tab.worktree_id.clone(), tab.group_id, "a.txt".to_owned()),
        clash,
    ];

    workspace.repair();

    assert_eq!(
        workspace
            .file_tabs
            .iter()
            .map(|it| it.id)
            .collect::<Vec<_>>(),
        [kept.id]
    );
    assert!(
        workspace.tab(tab.id).is_some(),
        "the terminal tab keeps its id"
    );
}

#[test]
fn an_all_changes_tab_is_one_a_worktree_and_never_takes_another_tabs_id() {
    let (mut workspace, tab) = consistent_workspace();
    let kept = AllChangesTab::new(tab.worktree_id.clone(), tab.group_id);
    let mut clash = AllChangesTab::new(tab.worktree_id.clone(), tab.group_id);
    clash.id = tab.id;
    workspace.all_changes_tabs = vec![
        clash,
        kept.clone(),
        AllChangesTab::new(tab.worktree_id.clone(), tab.group_id),
        AllChangesTab::new(WorktreeId::new("/repos/gone"), tab.group_id),
    ];

    workspace.repair();

    check_invariants(&workspace, "all changes tabs");
    assert_eq!(
        workspace
            .all_changes_tabs
            .iter()
            .map(|it| it.id)
            .collect::<Vec<_>>(),
        [kept.id]
    );
}

#[test]
fn a_worktree_id_listed_twice_keeps_the_copy_whose_project_is_still_there() {
    let mut workspace = read(
        r#"{ "projects": [ { "path": "file:///repos/demo/" } ],
             "worktrees": [
               { "path": "file:///repos/demo/", "projectID": "/repos/gone", "head": "a", "branch": "dead" },
               { "path": "file:///repos/demo/", "projectID": "/repos/demo", "head": "a", "branch": "live" } ] }"#,
    );
    assert_eq!(workspace.worktrees.len(), 2);
    workspace.repair();
    check_invariants(&workspace, "duplicate worktree");
    assert_eq!(
        workspace
            .worktrees
            .iter()
            .map(|it| it.branch.as_deref())
            .collect::<Vec<_>>(),
        [Some("live")]
    );
}

#[test]
fn a_tab_id_listed_twice_keeps_the_copy_whose_worktree_and_panes_are_still_there() {
    let tab = TabId::new();
    let (dead, gone, live) = (PaneId::new(), PaneId::new(), PaneId::new());
    let mut workspace = read(&format!(
        r#"{{ "projects": [ {{ "path": "file:///repos/demo/" }} ],
             "worktrees": [ {{ "path": "file:///repos/demo/", "projectID": "/repos/demo", "head": "a" }} ],
             "tabs": [ {}, {}, {} ],
             "sessions": [ {{ "id": "{live}", "worktreeID": "/repos/demo", "workingDirectory": "file:///repos/demo/", "title": "" }} ] }}"#,
        tab_json(tab, "/repos/gone", gone),
        tab_json(tab, "/repos/demo", dead),
        tab_json(tab, "/repos/demo", live),
    ));
    workspace.repair();
    check_invariants(&workspace, "duplicate tab");
    assert_eq!(
        workspace
            .tabs
            .iter()
            .map(|it| it.focused_session_id)
            .collect::<Vec<_>>(),
        [live]
    );
    assert_eq!(
        workspace
            .sessions
            .iter()
            .map(|it| it.id)
            .collect::<Vec<_>>(),
        [live]
    );
}

#[test]
fn a_project_listed_twice_keeps_its_first_entry_and_its_worktrees() {
    let mut workspace = read(
        r#"{ "projects": [
               { "path": "file:///repos/demo/", "settings": { "branchPrefix": "k/" } },
               { "path": "file:///repos/x/../demo", "isExpanded": false } ],
             "worktrees": [
               { "path": "file:///repos/demo/", "projectID": "/repos/demo", "head": "a" },
               { "path": "file:///repos/demo/", "projectID": "/repos/demo", "head": "a" } ] }"#,
    );
    workspace.repair();
    check_invariants(&workspace, "duplicate project");
    assert_eq!(workspace.projects.len(), 1);
    assert_eq!(
        workspace.projects[0].settings.branch_prefix.as_deref(),
        Some("k/")
    );
    assert_eq!(workspace.worktrees.len(), 1);
}

#[test]
fn a_path_two_projects_list_keeps_a_row_in_each_and_takes_one_block() {
    let (mut workspace, _) = consistent_workspace();
    let copy = Project::new(Path::new("/repos/copy"));
    let shared = other_worktree(&workspace, "/repos/demo-b");
    let mut listed_again = shared.clone();
    listed_again.project_id = copy.id().clone();
    workspace.projects.push(copy);
    workspace.worktrees.extend([shared.clone(), listed_again]);

    assert_eq!(workspace.worktrees_without_ports().len(), 1);
    workspace.repair();

    assert_eq!(workspace.worktrees.len(), 3);
    assert_eq!(workspace.port_blocks.get(shared.id()), Some(&1));
}

#[test]
fn a_state_file_from_before_port_blocks_gives_each_worktree_one_on_load() {
    let (mut workspace, tab) = consistent_workspace();
    let other = other_worktree(&workspace, "/repos/demo-b");
    let other_id = other.id().clone();
    workspace.worktrees.push(other);
    let mut written = serde_json::to_value(&workspace).unwrap();
    written.as_object_mut().unwrap().remove("portBlocks");

    let mut loaded: SavedWorkspace = serde_json::from_value(written).unwrap();
    loaded.repair();

    assert_eq!(loaded.port_of(&tab.worktree_id), Some(3000));
    assert_eq!(loaded.port_of(&other_id), Some(3010));
}

#[test]
fn a_block_for_a_missing_or_bare_worktree_goes_and_a_shared_or_negative_one_is_given_again() {
    let (mut workspace, tab) = consistent_workspace();
    let other = other_worktree(&workspace, "/repos/demo-b");
    let other_id = other.id().clone();
    workspace.worktrees.push(other);
    workspace.port_blocks = BTreeMap::from([
        (WorktreeId::new("/repos/nowhere"), 0),
        (tab.worktree_id.clone(), 2),
        (other_id.clone(), 2),
    ]);
    workspace.repair();
    assert_eq!(
        workspace.port_blocks,
        BTreeMap::from([(tab.worktree_id.clone(), 2), (other_id.clone(), 0)])
    );

    workspace.port_blocks = BTreeMap::from([(tab.worktree_id.clone(), -1), (other_id.clone(), 0)]);
    workspace.repair();
    assert_eq!(
        workspace.port_blocks,
        BTreeMap::from([(tab.worktree_id.clone(), 1), (other_id.clone(), 0)])
    );

    workspace.worktrees[0].is_bare = true;
    workspace.port_blocks = BTreeMap::from([(tab.worktree_id, 1), (other_id.clone(), 1)]);
    workspace.repair();
    assert_eq!(workspace.port_blocks, BTreeMap::from([(other_id, 1)]));
}

#[test]
fn a_block_no_setting_could_fit_has_no_port_and_is_given_again_on_repair() {
    let (mut workspace, tab) = consistent_workspace();
    workspace.port_blocks = BTreeMap::from([(tab.worktree_id.clone(), 1_000_000_000_000_000_000)]);
    assert_eq!(workspace.port_of(&tab.worktree_id), None);
    workspace.repair();
    assert_eq!(workspace.port_of(&tab.worktree_id), Some(3000));
}

#[test]
fn a_retired_agent_is_forgotten_wherever_the_file_names_it() {
    let (mut workspace, _) = consistent_workspace();
    workspace.preferred_agent_id = Some("aider".to_owned());
    workspace.rename_agent_id = Some("cursor-agent".to_owned());
    workspace.rename_model = Some("m".to_owned());
    workspace.rename_effort = Some("low".to_owned());
    workspace.sessions[0].agent_id = Some("aider".to_owned());
    workspace.sessions[0].title = "Aider".to_owned();
    workspace.projects[0].settings.agent_flags = Some("--yes".to_owned());
    let mut kept_project = Project::new(Path::new("/repos/kept"));
    kept_project.settings.preferred_agent_id = Some("claude".to_owned());
    kept_project.settings.agent_flags = Some("--model haiku".to_owned());
    let mut retired_override = Project::new(Path::new("/repos/override"));
    retired_override.settings.preferred_agent_id = Some("cursor-agent".to_owned());
    workspace
        .projects
        .extend([kept_project.clone(), retired_override]);

    workspace.forget_retired_agents();

    assert_eq!(workspace.preferred_agent_id, None);
    assert_eq!(
        (
            workspace.rename_agent_id.as_ref(),
            workspace.rename_model.as_ref(),
            workspace.rename_effort.as_ref()
        ),
        (None, None, None)
    );
    assert_eq!(
        (
            workspace.sessions[0].agent_id.as_ref(),
            workspace.sessions[0].title.as_str()
        ),
        (None, "")
    );
    assert_eq!(workspace.projects[0].settings, ProjectSettings::default());
    assert_eq!(workspace.projects[1], kept_project);
    assert_eq!(workspace.projects[2].settings, ProjectSettings::default());
}

type Damage = fn(&mut SavedWorkspace);

fn ungroup_every_tab(workspace: &mut SavedWorkspace) {
    for tab in &mut workspace.tabs {
        tab.group_id = GroupId::unassigned();
    }
}

const DAMAGE: [Damage; 20] = [
    |it| {
        it.sessions.push(TerminalSession::new(
            WorktreeId::new("/nowhere"),
            PathBuf::from("/n"),
            "x".to_owned(),
        ))
    },
    |it| {
        it.tabs.push(TerminalTab::with_session(
            WorktreeId::new("/nowhere"),
            GroupId::unassigned(),
            PaneId::new(),
        ))
    },
    |it| it.tab_groups[0].shown_tab_id = Some(TabId::new()),
    |it| {
        it.tab_groups
            .push(TabGroup::new(WorktreeId::new("/nowhere")))
    },
    |it| it.tab_groups.push(it.tab_groups[0].clone()),
    |it| it.tab_groups[0].weight = 0.0,
    |it| {
        let id = it.worktrees[0].id().clone();
        it.focused_group_by_worktree.insert(id, GroupId::new());
    },
    |it| {
        let group = it.tab_groups[0].id;
        it.focused_group_by_worktree
            .insert(WorktreeId::new("/nowhere"), group);
    },
    ungroup_every_tab,
    |it| it.selected_worktree_id = Some(WorktreeId::new("/nowhere")),
    |it| {
        it.custom_worktree_names
            .insert(WorktreeId::new("/nowhere"), "Ghost".to_owned());
    },
    |it| {
        let id = it.worktrees[0].id().clone();
        it.custom_worktree_names.insert(id, "  ".to_owned());
    },
    |it| {
        it.hidden_worktree_ids.insert(WorktreeId::new("/nowhere"));
    },
    |it| {
        it.worktrees.push(Worktree::new(
            Path::new("/x"),
            ProjectId::new("/gone"),
            "h".to_owned(),
        ))
    },
    |it| {
        let tab = &mut it.tabs[0];
        let ghost = PaneId::new();
        let panes = vec![PaneNode::Terminal(ghost), tab.root.clone()];
        tab.root = PaneNode::split(SplitAxis::Vertical, panes);
        tab.focused_session_id = ghost;
    },
    |it| {
        let tab = TerminalTab::new(
            it.worktrees[0].id().clone(),
            it.tab_groups[0].id,
            PaneNode::split(SplitAxis::Horizontal, Vec::new()),
            PaneId::new(),
        );
        it.tabs.push(tab);
    },
    |it| it.projects.push(it.projects[0].clone()),
    |it| it.worktrees.push(it.worktrees[0].clone()),
    |it| it.sessions.push(it.sessions[0].clone()),
    |it| it.sessions[0].worktree_id = WorktreeId::new("/nowhere"),
];

#[test]
fn repair_is_complete_and_idempotent_on_random_damage() {
    for seed in random_seeds(&[7, 11, 19, 23, 29, 31, 37, 41]) {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let (mut workspace, _) = consistent_workspace();
        for _ in 0..rng.random_range(1..=6) {
            DAMAGE.choose(&mut rng).unwrap()(&mut workspace);
        }

        workspace.repair();

        check_invariants(&workspace, &format!("seed {seed}"));
        let mut again = workspace.clone();
        again.repair();
        assert_eq!(again, workspace, "seed {seed}: repair is not idempotent");
        assert_eq!(
            workspace.projects.len(),
            1,
            "seed {seed}: repair must never drop a project"
        );
    }
}

fn random_tree(rng: &mut ChaCha8Rng, depth: usize, pool: &[PaneId], ghost: PaneId) -> PaneNode {
    if depth == 0 || rng.random_range(0..3) == 0 {
        return PaneNode::Terminal(if rng.random() {
            ghost
        } else {
            *pool.choose(rng).unwrap()
        });
    }
    let count = rng.random_range(0..=3);
    let panes: Vec<(PaneNode, f64)> = (0..count)
        .map(|_| {
            let pane = random_tree(rng, depth - 1, pool, ghost);
            (pane, if rng.random() { 1.0 } else { 2.0 })
        })
        .collect();
    let axis = if rng.random() {
        SplitAxis::Horizontal
    } else {
        SplitAxis::Vertical
    };
    PaneNode::weighted_split(axis, panes)
}

#[test]
fn random_trees_repair_completely_and_idempotently() {
    for seed in random_seeds(&[41, 43, 47, 53, 59, 61, 67, 71]) {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let (mut workspace, tab) = consistent_workspace();
        let pool: Vec<TerminalSession> = (0..6).map(|_| session_in(&workspace)).collect();
        let ids: Vec<PaneId> = pool.iter().map(|it| it.id).collect();
        let ghost = PaneId::new();
        workspace.sessions = pool;
        workspace.tabs.clear();
        workspace.tab_groups.clear();
        for _ in 0..rng.random_range(1..=4) {
            let root = random_tree(&mut rng, 3, &ids, ghost);
            let focused = root
                .session_ids()
                .choose(&mut rng)
                .copied()
                .unwrap_or(ghost);
            workspace.tabs.push(TerminalTab::new(
                tab.worktree_id.clone(),
                GroupId::unassigned(),
                root,
                focused,
            ));
        }

        workspace.repair();

        check_invariants(&workspace, &format!("seed {seed}"));
        let mut again = workspace.clone();
        again.repair();
        assert_eq!(again, workspace, "seed {seed}: repair is not idempotent");
    }
}

#[test]
fn a_large_workspace_saves_loads_and_repairs_without_a_quadratic() {
    let mut workspace = SavedWorkspace::default();
    for project_number in 0..20 {
        let project = Project::new(Path::new(&format!("/repos/p{project_number}")));
        for worktree_number in 0..10 {
            let mut worktree = Worktree::new(
                Path::new(&format!(
                    "/repos/p{project_number}-trees/w{worktree_number}"
                )),
                project.id().clone(),
                "abc".to_owned(),
            );
            worktree.branch = Some(format!("w{worktree_number}"));
            let mut group = TabGroup::new(worktree.id().clone());
            for _ in 0..10 {
                let a = TerminalSession::new(
                    worktree.id().clone(),
                    worktree.folder().to_path_buf(),
                    "a".to_owned(),
                );
                let b = TerminalSession::new(
                    worktree.id().clone(),
                    worktree.folder().to_path_buf(),
                    "b".to_owned(),
                );
                let root = PaneNode::split(
                    SplitAxis::Horizontal,
                    vec![PaneNode::Terminal(a.id), PaneNode::Terminal(b.id)],
                );
                let tab = TerminalTab::new(worktree.id().clone(), group.id, root, a.id);
                group.tab_order.push(tab.id);
                group.shown_tab_id = Some(tab.id);
                workspace.tabs.push(tab);
                workspace.sessions.extend([a, b]);
            }
            workspace
                .focused_group_by_worktree
                .insert(worktree.id().clone(), group.id);
            workspace.tab_groups.push(group);
            workspace.worktrees.push(worktree);
        }
        workspace.projects.push(project);
    }
    workspace.settle_port_blocks(&BTreeSet::new());
    assert_eq!(workspace.tabs.len(), 2000);

    let started = std::time::Instant::now();
    let loaded = round_tripped(&workspace);
    let mut repaired = loaded.clone();
    repaired.repair();

    assert_eq!(loaded, workspace);
    assert_eq!(repaired, loaded, "a consistent workspace is left alone");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "took {:?}",
        started.elapsed()
    );
}

#[test]
fn a_saved_session_keeps_its_command_conversation_and_action() {
    let session = PaneId::new();
    let workspace = read(&format!(
        r#"{{ "sessions": [ {{ "id": "{session}", "worktreeID": "/repos/demo", "workingDirectory": "file:///repos/demo/",
               "title": "", "command": ["claude", "--continue"], "agentID": "claude",
               "agentConversationID": "c-1", "actionName": "Server" }} ] }}"#
    ));
    let read_back = &workspace.sessions[0];
    assert_eq!(read_back.agent_conversation_id.as_deref(), Some("c-1"));
    assert_eq!(read_back.action_name.as_deref(), Some("Server"));
    let written: Value = serde_json::to_value(read_back).unwrap();
    assert_eq!(written["command"], json!(["claude", "--continue"]));
}

#[test]
fn a_decomposed_folder_name_keeps_its_tabs_names_and_blocks_through_repair() {
    let decomposed = "/repos/re\u{301}sume\u{301}";
    let url = "file:///repos/re%CC%81sume%CC%81/";
    let (session, tab, group) = (PaneId::new(), TabId::new(), GroupId::new());
    let mut workspace = read(&format!(
        r#"{{ "projects": [ {{ "path": "{url}" }} ],
             "worktrees": [ {{ "path": "{url}", "projectID": "{decomposed}", "head": "a" }} ],
             "sessions": [ {{ "id": "{session}", "worktreeID": "{decomposed}", "workingDirectory": "{url}", "title": "" }} ],
             "tabs": [ {{ "id": "{tab}", "worktreeID": "{decomposed}", "groupID": "{group}",
                         "root": {{ "terminal": {{ "_0": "{session}" }} }}, "focusedSessionID": "{session}" }} ],
             "tabGroups": [ {{ "id": "{group}", "worktreeID": "{decomposed}", "weight": 1, "activeTabID": "{tab}", "tabOrder": ["{tab}"] }} ],
             "focusedGroupByWorktree": {{ "{decomposed}": "{group}" }},
             "selectedWorktreeID": "{decomposed}",
             "worktreeNames": {{ "{decomposed}": "CV" }},
             "hiddenWorktrees": [ "{decomposed}" ],
             "portBlocks": {{ "{decomposed}": 4 }} }}"#
    ));

    workspace.repair();

    check_invariants(&workspace, "decomposed name");
    let id = workspace.worktrees[0].id().clone();
    assert_eq!(workspace.tabs.len(), 1);
    assert_eq!(workspace.sessions.len(), 1);
    assert_eq!(workspace.selected_worktree_id.as_ref(), Some(&id));
    assert_eq!(
        workspace.custom_worktree_names.get(&id).map(String::as_str),
        Some("CV")
    );
    assert!(workspace.hidden_worktree_ids.contains(&id));
    assert_eq!(workspace.port_blocks.get(&id), Some(&4));
    assert_eq!(workspace.active_tab(&id).map(|it| it.id), Some(tab));
}

#[test]
fn a_projects_shell_is_its_own_else_the_globals_which_names_no_file_on_another_host() {
    let workspace = SavedWorkspace {
        preferred_shell_id: Some("custom".to_owned()),
        custom_shell_path: "/opt/fish".to_owned(),
        ..SavedWorkspace::default()
    };
    let mut project = Project::new(Path::new("/code/widgets"));
    let shell = |project: &Project| workspace.shell_path_for(project);

    assert_eq!(shell(&project).as_deref(), Some("/opt/fish"));
    project.host = Some("build-box".to_owned());
    assert_eq!(shell(&project), None);
    project.settings.preferred_shell_id = Some("/bin/bash".to_owned());
    assert_eq!(shell(&project).as_deref(), Some("/bin/bash"));
    project.host = None;
    project.settings.preferred_shell_id = Some("login".to_owned());
    assert_eq!(shell(&project), None);
}

#[test]
fn a_global_editor_or_shell_saved_blank_or_as_none_is_no_choice() {
    let with_both = |editor: &str, shell: &str| SavedWorkspace {
        preferred_editor_id: Some(editor.to_owned()),
        preferred_shell_id: Some(shell.to_owned()),
        ..SavedWorkspace::default()
    };
    for (editor, shell) in [("", ""), ("none", "login")] {
        let workspace = with_both(editor, shell);
        assert_eq!(workspace.global_editor_id(), None, "{editor:?}");
        assert_eq!(workspace.global_shell_id(), None, "{shell:?}");
    }
    let chosen = with_both("zed", "/bin/zsh");
    assert_eq!(chosen.global_editor_id(), Some("zed"));
    assert_eq!(chosen.global_shell_id(), Some("/bin/zsh"));
}

#[test]
fn a_project_on_another_host_follows_no_global_shell() {
    let workspace = SavedWorkspace {
        preferred_shell_id: Some("/bin/zsh".to_owned()),
        ..SavedWorkspace::default()
    };
    let mut project = Project::new(Path::new("/code/widgets"));
    assert_eq!(workspace.global_shell_id_for(&project), Some("/bin/zsh"));
    project.host = Some("build-box".to_owned());
    assert_eq!(workspace.global_shell_id_for(&project), None);
}
