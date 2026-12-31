use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use multishell_test_support::scratch::{mode_of, scratch_dir, set_mode, set_mode_until_dropped};
use tempfile::TempDir;

use super::*;
use crate::model::project::Project;
use crate::model::session::TerminalSession;
use crate::model::settings::{
    ChangeScope, FileTabLayout, FileTabRendering, GitStatusIndicator, ShortcutCommand,
    ShortcutOverride, WorktreeSettings, WorktreeSortOrder,
};
use crate::model::tabs::{TabGroup, TabId, TerminalTab};
use crate::model::workspace::test_support::{check_invariants, consistent_workspace};
use crate::model::worktree::{Worktree, WorktreeId};
use crate::shared::files_panel::FilesPanelMode;
use crate::shared::id::PaneId;
use crate::shared::layout::{ProjectPlacement, SplitAxis};

mod random_operations;

const DEMO_STATE: &str = r#"{"projects":[{"path":"file:///repos/demo/"}]}"#;

pub(super) const NO_FILE: &str = "/nonexistent/multishell-state.json";

pub(super) fn store_saving_nowhere(workspace: SavedWorkspace) -> WorkspaceStore {
    WorkspaceStore::new(workspace, StateFile::new(PathBuf::from(NO_FILE)))
}

/// `/repos/demo` and its main worktree.
pub(super) fn demo_store() -> (WorkspaceStore, WorktreeId) {
    let project = Project::new(Path::new("/repos/demo"));
    let worktree = Worktree::new(project.folder(), project.id().clone(), "a".to_owned());
    let id = worktree.id().clone();
    let mut workspace = SavedWorkspace {
        projects: vec![project],
        worktrees: vec![worktree],
        ..SavedWorkspace::default()
    };
    workspace.settle_port_blocks(&BTreeSet::new());
    (store_saving_nowhere(workspace), id)
}

fn scratch_state_file(holding: &str) -> (TempDir, PathBuf) {
    let directory = scratch_dir("state");
    let file = directory.path().join("state.json");
    fs::write(&file, holding).unwrap();
    (directory, file)
}

fn folders(workspace: &SavedWorkspace) -> Vec<&Path> {
    workspace.projects.iter().map(Project::folder).collect()
}

fn store_at(file: &Path) -> (WorkspaceStore, Option<LoadError>) {
    WorkspaceStore::restored_from(StateFile::new(file.to_path_buf()))
}

#[test]
fn a_file_edited_by_hand_loads_with_a_whole_number_written_as_a_fraction_and_a_key_twice() {
    let (_directory, file) = scratch_state_file(
        r#"{ "projects": [ { "path": "file:///repos/demo/" } ], "hookTimeoutSeconds": 60.0,
             "customShellPath": "/bin/first", "customShellPath": "/bin/second",
             "agentFlags": { "claude": "--first", "claude": "--second" } }"#,
    );

    let workspace = StateFile::new(file).load().unwrap();

    assert_eq!(folders(&workspace), [Path::new("/repos/demo")]);
    assert_eq!(workspace.project_hook_timeout_seconds, 60);
    assert_eq!(workspace.custom_shell_path, "/bin/first");
    assert_eq!(workspace.agent_flags["claude"], "--first");
}

#[test]
fn a_whole_number_a_hand_edit_spells_as_no_file_of_ours_does_still_loads() {
    for (spelled, seconds) in [("-0", 0), ("-0.0", 0), ("1e16", 10_000_000_000_000_000)] {
        let (_directory, file) =
            scratch_state_file(&format!("{{ \"hookTimeoutSeconds\": {spelled} }}"));

        let workspace = StateFile::new(file).load().unwrap();

        assert_eq!(workspace.project_hook_timeout_seconds, seconds, "{spelled}");
    }
}

#[test]
fn a_value_the_file_cannot_take_is_said_with_its_line() {
    for value in ["60.5", "\"sixty\"", "1e19"] {
        let (_directory, file) =
            scratch_state_file(&format!("{{\n  \"hookTimeoutSeconds\": {value}\n}}"));

        let failure = StateFile::new(file).load().unwrap_err().to_string();

        assert!(failure.contains("invalid"), "{failure}");
        assert!(failure.contains("at line 2 column"), "{failure}");
    }
}

#[test]
fn state_written_before_a_field_existed_still_loads() {
    let (_directory, file) = scratch_state_file(
        r#"{ "projects": [ { "path": "file:///repos/demo/" } ], "worktrees": [], "sessions": [] }"#,
    );

    let workspace = StateFile::new(file).load().unwrap();

    assert_eq!(workspace.projects[0].name(), "demo");
}

#[test]
fn state_edited_by_hand_to_open_with_a_byte_order_mark_still_loads() {
    let (_directory, file) = scratch_state_file(&format!("\u{feff}{DEMO_STATE}"));

    let workspace = StateFile::new(file).load().unwrap();

    assert_eq!(folders(&workspace), [Path::new("/repos/demo")]);
}

#[test]
fn a_missing_state_file_loads_as_a_new_workspace() {
    let directory = scratch_dir("state");
    let file = StateFile::new(directory.path().join("state.json"));
    assert_eq!(file.load().unwrap(), SavedWorkspace::default());
}

#[test]
fn a_save_writes_through_a_linked_state_file_rather_than_replacing_it() {
    let (directory, tracked) = scratch_state_file("{}");
    let link = directory.path().join("linked-state.json");
    symlink(&tracked, &link).unwrap();
    let mut workspace = SavedWorkspace::default();
    workspace
        .projects
        .push(Project::new(Path::new("/repos/demo")));

    StateFile::new(link.clone()).save(&workspace).unwrap();

    assert_eq!(fs::read_link(&link).unwrap(), tracked);
    assert_eq!(
        folders(&StateFile::new(tracked).load().unwrap()),
        [Path::new("/repos/demo")]
    );
}

#[test]
fn a_link_whose_target_folder_went_mid_session_is_not_saved_through() {
    let directory = scratch_dir("statelinkaway");
    let dotfiles = directory.path().join("dotfiles");
    fs::create_dir(&dotfiles).unwrap();
    fs::write(dotfiles.join("state.json"), "{}").unwrap();
    let link = directory.path().join("state.json");
    symlink(dotfiles.join("state.json"), &link).unwrap();
    let file = StateFile::new(link);
    fs::remove_dir_all(&dotfiles).unwrap();

    let saved = file.save(&SavedWorkspace::default());

    assert!(
        matches!(saved, Err(SaveError::DanglingLink { .. })),
        "{saved:?}"
    );
    assert!(!dotfiles.exists());
}

#[test]
fn unreadable_state_is_moved_aside_not_overwritten() {
    let (directory, file) = scratch_state_file("not json");

    let loaded = StateFile::new(file.clone()).load();

    let Err(LoadError::Unreadable {
        backup,
        failure: ReadFailure::Decode(_),
    }) = loaded
    else {
        panic!("unreadable state loaded: {loaded:?}");
    };
    assert!(!file.exists());
    assert!(backup.to_string_lossy().ends_with(".broken.json"));
    assert_eq!(backup.parent(), Some(directory.path()));
    assert_eq!(
        fs::read_to_string(&backup).unwrap(),
        "not json",
        "the error names the file written"
    );
}

#[test]
fn state_that_will_not_open_is_moved_aside_as_well_as_state_that_will_not_decode() {
    let (_directory, file) = scratch_state_file(DEMO_STATE);
    set_mode(&file, 0o000);
    if fs::read(&file).is_ok() {
        return;
    }

    let loaded = StateFile::new(file.clone()).load();

    let Err(LoadError::Unreadable {
        backup,
        failure: ReadFailure::Read(_),
    }) = loaded
    else {
        panic!("{loaded:?}");
    };
    assert!(!file.exists(), "left where a save would land");
    assert!(backup.symlink_metadata().is_ok(), "the error names it");
}

#[test]
fn every_saved_field_loads_back_as_it_was_saved() {
    let directory = scratch_dir("state");
    let (mut workspace, _) = consistent_workspace();
    workspace
        .custom_worktree_names
        .insert(WorktreeId::new("/repos/demo"), "trunk".to_owned());
    workspace.preferred_agent_id = Some("claude".to_owned());
    workspace.custom_agent_command = "my-agent --flag".to_owned();
    workspace
        .agent_flags
        .insert("claude".to_owned(), "--model haiku".to_owned());
    workspace.auto_starts_agent = true;
    workspace.preferred_shell_id = Some("/opt/homebrew/bin/fish".to_owned());
    workspace.custom_shell_path = "/usr/local/bin/zsh".to_owned();
    workspace.preferred_editor_id = Some("vscode".to_owned());
    workspace.custom_editor_command = "edit {path}".to_owned();
    workspace.opens_terminal_on_select = false;
    workspace.shows_active_worktrees_first = true;
    workspace.confirms_worktree_removal = false;
    workspace.deletes_branch_with_worktree = true;
    workspace.trashes_removed_worktrees = false;
    workspace.project_hook_timeout_seconds = 5;
    workspace.sends_conflicts_to_preferred_agent = true;
    workspace.shows_files_panel = true;
    workspace.shows_ignored_files = false;
    workspace.shows_all_terminals = true;
    workspace.worktree_defaults = WorktreeSettings {
        worktree_directory: "trees".to_owned(),
        branch_prefix: "me/".to_owned(),
    };
    workspace.worktree_sort_order = WorktreeSortOrder::CommittedNewestFirst;
    workspace.git_status_indicator = GitStatusIndicator::StagedOnly;
    workspace.file_tab_layout = FileTabLayout::Split;
    workspace.file_tab_rendering = FileTabRendering::Rendered;
    workspace.files_panel_mode = FilesPanelMode::Review;
    workspace.change_scope = ChangeScope::Branch;
    workspace
        .shortcut_overrides
        .set(Some(ShortcutOverride::NoKeys), ShortcutCommand::NewWorktree);
    workspace.port_block_start = 4000;
    workspace.port_block_size = 25;
    workspace
        .port_blocks
        .insert(WorktreeId::new("/repos/demo"), 2);
    let file = StateFile::new(directory.path().join("state.json"));

    file.save(&workspace).unwrap();

    assert_eq!(file.load().unwrap(), workspace);
}

#[test]
fn a_save_prepared_earlier_never_lands_over_one_prepared_later() {
    let directory = scratch_dir("ordered-save");
    let file = directory.path().join("state.json");
    let (mut store, _) = store_at(&file);
    store.add_project(Path::new("/repos/a"), None);
    let first = store.prepare_save().unwrap();
    store.add_project(Path::new("/repos/b"), None);
    let second = store.prepare_save().unwrap();

    assert!(second.write().unwrap().is_some_and(|written| written > 0));
    assert_eq!(
        first.write().unwrap(),
        None,
        "a save dropped for a later one reports nothing written"
    );

    assert_eq!(StateFile::new(file).load().unwrap().projects.len(), 2);
}

#[test]
fn a_save_lands_from_another_thread() {
    let directory = scratch_dir("threaded-save");
    let file = directory.path().join("state.json");
    let (mut store, _) = store_at(&file);
    store.add_project(Path::new("/repos/a"), None);
    let save = store.prepare_save().unwrap();

    std::thread::spawn(move || save.write())
        .join()
        .unwrap()
        .unwrap();

    assert_eq!(
        folders(&StateFile::new(file).load().unwrap()),
        [Path::new("/repos/a")]
    );
}

#[test]
fn a_state_file_moved_away_mid_session_lets_saving_resume() {
    let (directory, file) = scratch_state_file(DEMO_STATE);
    set_mode(&file, 0o000);
    let _restored = set_mode_until_dropped(directory.path(), 0o500);
    if fs::read(&file).is_ok() {
        return;
    }
    let (mut store, _) = store_at(&file);
    assert!(store.refuses_to_save());

    set_mode(directory.path(), 0o755);
    fs::rename(&file, directory.path().join("kept.json")).unwrap();
    store.add_project(Path::new("/repos/other"), None);
    store.save().unwrap();

    assert!(!store.refuses_to_save());
    assert_eq!(
        folders(&StateFile::new(file).load().unwrap()),
        [Path::new("/repos/other")]
    );
}

#[test]
fn a_state_file_in_a_folder_that_cannot_be_searched_is_never_saved_over() {
    let (directory, file) = scratch_state_file(DEMO_STATE);
    let _restored = set_mode_until_dropped(directory.path(), 0o600);
    if fs::read(&file).is_ok() {
        return;
    }

    let (mut store, error) = store_at(&file);
    set_mode(directory.path(), 0o755);
    store.add_project(Path::new("/repos/other"), None);
    let _ = store.save();

    assert!(error.is_some());
    assert!(store.refuses_to_save());
    assert_eq!(fs::read_to_string(&file).unwrap(), DEMO_STATE);
}

#[test]
fn a_state_file_that_cannot_be_moved_aside_is_never_saved_over() {
    let (directory, file) = scratch_state_file(DEMO_STATE);
    set_mode(&file, 0o000);
    let _restored = set_mode_until_dropped(directory.path(), 0o500);
    if fs::read(&file).is_ok() {
        return;
    }

    let (mut store, error) = store_at(&file);

    assert!(
        matches!(error, Some(LoadError::Unmovable { .. })),
        "{error:?}"
    );
    assert!(store.refuses_to_save());
    assert!(
        store.workspace().projects.is_empty(),
        "it did start empty; that is the danger"
    );
    store.add_project(Path::new("/repos/other"), None);
    store.save().unwrap();
    assert!(store.prepare_save().is_none());

    set_mode(&file, 0o644);
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        DEMO_STATE,
        "the user's own state is untouched"
    );
}

#[test]
fn restoring_repairs_dangling_references_before_the_store_sees_them() {
    let directory = scratch_dir("state");
    let file = directory.path().join("state.json");
    let project = Project::new(Path::new("/repos/demo"));
    let worktree = Worktree::new(project.folder(), project.id().clone(), "a".to_owned());
    let mut workspace = SavedWorkspace::default();
    workspace.sessions.push(TerminalSession::new(
        worktree.id().clone(),
        worktree.folder().to_path_buf(),
        "x".to_owned(),
    ));
    workspace.worktrees = vec![
        worktree.clone(),
        Worktree::new(
            Path::new("/repos/orphan"),
            ProjectId::new("/repos/gone"),
            "b".to_owned(),
        ),
    ];
    workspace.projects.push(project);
    StateFile::new(file.clone()).save(&workspace).unwrap();

    let (store, error) = store_at(&file);

    assert!(error.is_none());
    assert_eq!(store.workspace().worktrees, [worktree]);
    assert!(
        store.workspace().sessions.is_empty(),
        "a session no tab shows would get a shell nobody can close"
    );
}

#[test]
fn a_state_file_with_one_unreadable_tab_restores_everything_else() {
    let (kept, orphaned, kept_tab) = (PaneId::new(), PaneId::new(), TabId::new());
    let session = |id: PaneId| {
        format!(
            r#"{{ "id": "{id}", "worktreeID": "/repos/demo", "workingDirectory": "file:///repos/demo/", "title": "sh" }}"#
        )
    };
    let (_directory, file) = scratch_state_file(&format!(
        r#"{{ "projects": [ {{ "path": "file:///repos/demo/" }} ],
             "worktrees": [ {{ "path": "file:///repos/demo/", "projectID": "/repos/demo", "head": "a" }} ],
             "sessions": [ {}, {} ],
             "tabs": [
               {{ "id": "{kept_tab}", "worktreeID": "/repos/demo", "focusedSessionID": "{kept}",
                  "root": {{ "terminal": {{ "_0": "{kept}" }} }} }},
               {{ "id": "{}", "worktreeID": "/repos/demo", "focusedSessionID": "{orphaned}",
                  "root": {{ "stack": {{ "pages": [ {{ "terminal": {{ "_0": "{orphaned}" }} }} ] }} }} }} ],
             "activeTabByWorktree": {{ "/repos/demo": "{kept_tab}" }} }}"#,
        session(kept),
        session(orphaned),
        TabId::new(),
    ));

    let (store, error) = store_at(&file);

    assert!(error.is_none(), "{error:?}");
    let workspace = store.workspace();
    assert_eq!(workspace.projects[0].name(), "demo");
    assert_eq!(
        workspace.tabs.iter().map(|it| it.id).collect::<Vec<_>>(),
        [kept_tab]
    );
    assert_eq!(
        workspace
            .sessions
            .iter()
            .map(|it| it.id)
            .collect::<Vec<_>>(),
        [kept]
    );
    assert_eq!(
        workspace
            .active_tab(&WorktreeId::new("/repos/demo"))
            .map(|it| it.id),
        Some(kept_tab)
    );
    check_invariants(workspace, "restored");
    assert!(file.exists(), "nothing was moved aside");
}

#[test]
fn a_worktree_two_projects_list_keeps_its_tab_after_a_restore() {
    let directory = scratch_dir("state");
    let file = directory.path().join("state.json");
    let original = Project::new(Path::new("/repos/original"));
    let copy = Project::new(Path::new("/repos/copy"));
    let shared = Worktree::new(
        Path::new("/repos/shared"),
        original.id().clone(),
        "a".to_owned(),
    );
    let mut listed_again = shared.clone();
    listed_again.project_id = copy.id().clone();
    let session = TerminalSession::new(
        shared.id().clone(),
        shared.folder().to_path_buf(),
        String::new(),
    );
    let mut group = TabGroup::new(shared.id().clone());
    let tab = TerminalTab::with_session(shared.id().clone(), group.id, session.id);
    group.tab_order = vec![tab.id];
    group.shown_tab_id = Some(tab.id);
    let mut workspace = SavedWorkspace {
        projects: vec![original, copy],
        worktrees: vec![shared, listed_again],
        sessions: vec![session],
        tabs: vec![tab.clone()],
        ..SavedWorkspace::default()
    };
    workspace
        .focused_group_by_worktree
        .insert(group.worktree_id.clone(), group.id);
    workspace.tab_groups.push(group);
    StateFile::new(file.clone()).save(&workspace).unwrap();

    let (store, _) = store_at(&file);

    assert_eq!(
        store.workspace().worktrees.len(),
        2,
        "one row per project and path"
    );
    assert_eq!(store.workspace().tabs, [tab]);
}

#[test]
fn a_linked_state_file_that_will_not_decode_keeps_its_link_and_is_saved_through() {
    let directory = scratch_dir("broken-linked-state");
    let target = directory.path().join("dotfiles/state.json");
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, "<<<<<<< HEAD").unwrap();
    let link = directory.path().join("state.json");
    symlink(&target, &link).unwrap();

    let (mut store, error) = store_at(&link);
    store.add_project(Path::new("/repos/other"), None);
    store.save().unwrap();

    let Some(LoadError::Unreadable { backup, .. }) = error else {
        panic!("{error:?}");
    };
    assert_eq!(fs::read_to_string(backup).unwrap(), "<<<<<<< HEAD");
    assert_eq!(fs::read_link(&link).unwrap(), target);
    assert_eq!(
        folders(&StateFile::new(target).load().unwrap()),
        [Path::new("/repos/other")]
    );
}

#[test]
fn a_linked_state_file_whose_target_is_away_is_said_so_and_not_saved_through() {
    let directory = scratch_dir("dangling-state");
    let target = directory.path().join("away/state.json");
    let link = directory.path().join("state.json");
    symlink(&target, &link).unwrap();

    let (mut store, error) = store_at(&link);
    store.add_project(Path::new("/repos/other"), None);
    store.save().unwrap();

    assert!(
        matches!(error, Some(LoadError::DanglingLink { .. })),
        "{error:?}"
    );
    assert!(!target.exists());
}

#[test]
fn a_linked_state_folder_whose_target_is_away_is_said_so_and_never_saved_over_once_back() {
    let directory = scratch_dir("dangling-state-folder");
    let target_folder = directory.path().join("away/Multishell");
    let linked_folder = directory.path().join("Multishell");
    symlink(&target_folder, &linked_folder).unwrap();

    let (mut store, error) = store_at(&linked_folder.join("state.json"));
    fs::create_dir_all(&target_folder).unwrap();
    let saved = target_folder.join("state.json");
    let mut workspace = SavedWorkspace::default();
    workspace
        .projects
        .push(Project::new(Path::new("/repos/kept")));
    StateFile::new(saved.clone()).save(&workspace).unwrap();
    store.save().unwrap();

    let Some(LoadError::DanglingLink { link, .. }) = error else {
        panic!("{error:?}");
    };
    assert_eq!(link, linked_folder);
    assert_eq!(
        folders(&StateFile::new(saved).load().unwrap()),
        [Path::new("/repos/kept")]
    );
}

#[test]
fn a_retired_agent_is_forgotten_on_restore() {
    let directory = scratch_dir("state");
    let file = directory.path().join("state.json");
    let workspace = SavedWorkspace {
        preferred_agent_id: Some("aider".to_owned()),
        ..SavedWorkspace::default()
    };
    StateFile::new(file.clone()).save(&workspace).unwrap();

    let (store, _) = store_at(&file);

    assert_eq!(store.workspace().preferred_agent_id, None);
}

#[test]
fn a_project_already_listed_is_not_added_twice() {
    let directory = scratch_dir("state");
    let (mut store, _) = store_at(&directory.path().join("state.json"));
    assert!(store.add_project(Path::new("/repos/demo"), None));
    assert!(!store.add_project(Path::new("/repos/demo/"), None));
    assert_eq!(store.workspace().projects.len(), 1);
}

#[test]
fn a_project_added_on_another_host_keeps_that_host_and_the_same_path_is_not_added_again_anywhere() {
    let directory = scratch_dir("state");
    let (mut store, _) = store_at(&directory.path().join("state.json"));

    assert!(store.add_project(Path::new("/srv/demo"), Some("build-box")));
    assert!(!store.add_project(Path::new("/srv/demo"), None));

    let projects = &store.workspace().projects;
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0].host.as_deref(), Some("build-box"));
}

#[test]
fn a_saved_state_file_saves_back_byte_for_byte() {
    let saved = include_bytes!("fixtures/full-state.json");
    let directory = scratch_dir("state");
    let file = directory.path().join("state.json");
    fs::write(&file, saved).unwrap();

    let (mut store, error) = store_at(&file);
    assert!(error.is_none(), "{error:?}");
    store.save().unwrap();

    assert_eq!(
        String::from_utf8(fs::read(&file).unwrap()).unwrap(),
        String::from_utf8(saved.to_vec()).unwrap()
    );
}

#[test]
fn a_saved_state_file_is_readable_by_others() {
    let directory = scratch_dir("state");
    let file = directory.path().join("state.json");
    let plain = directory.path().join("plain");
    fs::write(&plain, "").unwrap();

    StateFile::new(file.clone())
        .save(&SavedWorkspace::default())
        .unwrap();

    assert_eq!(
        mode_of(&file),
        mode_of(&plain),
        "the umask's mode, as a plain write gets"
    );
}

#[test]
fn a_setting_saved_as_null_reads_as_its_default() {
    let (_directory, file) = scratch_state_file(
        r#"{"projects":[{"path":"file:///repos/demo/","isExpanded":null}],
            "customAgentCommand":null,"agentFlags":null,"autoStartAgent":null,
            "worktreeNames":null,"showsFilesPanel":null}"#,
    );

    let (store, error) = store_at(&file);

    assert!(error.is_none(), "{error:?}");
    assert_eq!(folders(store.workspace()), [Path::new("/repos/demo")]);
    assert!(store.workspace().projects[0].is_expanded);
}

#[test]
fn a_state_file_the_user_made_private_stays_private_after_a_save() {
    let (_directory, file) = scratch_state_file(DEMO_STATE);
    set_mode(&file, 0o600);

    StateFile::new(file.clone())
        .save(&SavedWorkspace::default())
        .unwrap();

    assert_eq!(mode_of(&file), 0o600);
}

fn store_holding(workspace: &SavedWorkspace) -> (TempDir, WorkspaceStore) {
    let directory = scratch_dir("state");
    let file = directory.path().join("state.json");
    StateFile::new(file.clone()).save(workspace).unwrap();
    let (store, error) = store_at(&file);
    assert!(error.is_none(), "{error:?}");
    (directory, store)
}

#[test]
fn removing_a_project_drops_its_worktrees_tabs_sessions_names_and_ports() {
    let (mut workspace, _) = consistent_workspace();
    let worktree = workspace.worktrees[0].id().clone();
    workspace
        .custom_worktree_names
        .insert(worktree.clone(), "Checkout flow".to_owned());
    workspace.hidden_worktree_ids.insert(worktree.clone());
    let (_directory, mut store) = store_holding(&workspace);

    let removed = store.remove_project(&ProjectId::new("/repos/demo"));

    let left = store.workspace();
    assert_eq!(removed, [worktree]);
    assert!(left.projects.is_empty() && left.worktrees.is_empty());
    assert!(left.tabs.is_empty() && left.sessions.is_empty() && left.tab_groups.is_empty());
    assert!(left.custom_worktree_names.is_empty() && left.hidden_worktree_ids.is_empty());
    assert!(left.port_blocks.is_empty() && left.focused_group_by_worktree.is_empty());
    assert_eq!(left.selected_worktree_id, None);
}

#[test]
fn removing_a_project_leaves_a_worktree_another_project_lists_with_its_tab_and_name() {
    let (mut workspace, tab) = consistent_workspace();
    let copy = Project::new(Path::new("/repos/copy"));
    let mut listed_again = workspace.worktrees[0].clone();
    listed_again.project_id = copy.id().clone();
    let shared = listed_again.id().clone();
    workspace.projects.push(copy);
    workspace.worktrees.push(listed_again);
    workspace
        .custom_worktree_names
        .insert(shared.clone(), "Checkout flow".to_owned());
    let (_directory, mut store) = store_holding(&workspace);

    let removed = store.remove_project(&ProjectId::new("/repos/demo"));

    let left = store.workspace();
    assert!(removed.is_empty());
    assert_eq!(folders(left), [Path::new("/repos/copy")]);
    assert_eq!(left.worktrees.len(), 1);
    assert_eq!(left.tabs, [tab]);
    assert_eq!(
        left.custom_worktree_names.get(&shared).map(String::as_str),
        Some("Checkout flow")
    );
    assert!(left.port_blocks.contains_key(&shared));
}

fn store_with_projects(names: &[&str]) -> (TempDir, WorkspaceStore) {
    let directory = scratch_dir("state");
    let (mut store, _) = store_at(&directory.path().join("state.json"));
    for name in names {
        store.add_project(&Path::new("/repos").join(name), None);
    }
    (directory, store)
}

fn names(store: &WorkspaceStore) -> Vec<String> {
    store
        .workspace()
        .projects
        .iter()
        .map(Project::name)
        .collect()
}

#[test]
fn a_project_dropped_above_or_below_another_lands_on_that_side_of_it() {
    let (_directory, mut store) = store_with_projects(&["a", "b", "c"]);
    let id = |name: &str| ProjectId::new(Path::new("/repos").join(name));

    store.move_project(&id("c"), ProjectPlacement::Above, &id("a"));
    assert_eq!(names(&store), ["c", "a", "b"]);
    store.move_project(&id("c"), ProjectPlacement::Below, &id("b"));
    assert_eq!(names(&store), ["a", "b", "c"]);
    store.move_project(&id("a"), ProjectPlacement::Below, &id("b"));
    assert_eq!(names(&store), ["b", "a", "c"]);
    store.move_project(&id("c"), ProjectPlacement::Above, &id("a"));
    assert_eq!(names(&store), ["b", "c", "a"]);
}

#[test]
fn a_project_dropped_on_itself_or_an_unknown_one_stays_put() {
    let (_directory, mut store) = store_with_projects(&["a", "b"]);
    let a = &ProjectId::new("/repos/a");
    let elsewhere = &ProjectId::new("/elsewhere");

    store.move_project(a, ProjectPlacement::Below, a);
    store.move_project(a, ProjectPlacement::Below, elsewhere);
    store.move_project(elsewhere, ProjectPlacement::Above, a);

    assert_eq!(names(&store), ["a", "b"]);
}

#[test]
fn a_collapsed_project_is_saved_collapsed_and_an_unknown_one_changes_nothing() {
    let (_directory, mut store) = store_with_projects(&["a"]);
    store.set_expanded(&ProjectId::new("/repos/a"), false);
    store.set_expanded(&ProjectId::new("/repos/gone"), false);
    assert!(!store.workspace().projects[0].is_expanded);
    store.save().unwrap();

    let (reloaded, _) = store_at(store.state_file());
    assert!(!reloaded.workspace().projects[0].is_expanded);
}

#[test]
fn a_theme_chosen_is_saved_under_appearance_with_the_other_appearance_kept() {
    let mut workspace = SavedWorkspace::default();
    workspace.appearance.ui_font_size = 15.0;
    let (directory, mut store) = store_holding(&workspace);

    store.set_theme_id("nord");
    store.save().unwrap();

    let (reloaded, _) = store_at(&directory.path().join("state.json"));
    assert_eq!(reloaded.workspace().appearance.theme_id, "nord");
    assert_eq!(reloaded.workspace().appearance.ui_font_size, 15.0);
}

fn linked_worktree(workspace: &SavedWorkspace, branch: &str) -> Worktree {
    let project = workspace.projects[0].id().clone();
    let mut worktree = Worktree::new(&Path::new("/repos").join(branch), project, "b".to_owned());
    worktree.branch = Some(branch.to_owned());
    worktree
}

#[test]
fn a_refresh_adds_what_git_lists_and_gives_each_new_worktree_a_port_block() {
    let (workspace, _) = consistent_workspace();
    let main = workspace.worktrees[0].clone();
    let feat = linked_worktree(&workspace, "feat");
    let (_directory, mut store) = store_holding(&workspace);

    let discarded = store.replace_worktrees(
        vec![main, feat.clone()],
        &ProjectId::new("/repos/demo"),
        &BTreeSet::new(),
    );

    assert_eq!(discarded, Some(Vec::new()));
    assert_eq!(store.workspace().worktrees.len(), 2);
    assert_eq!(store.workspace().port_blocks.get(feat.id()), Some(&1));
}

#[test]
fn a_worktree_git_no_longer_lists_goes_with_its_tabs_unless_its_removal_is_under_way() {
    let (mut workspace, _) = consistent_workspace();
    let main = workspace.worktrees[0].clone();
    let feat = linked_worktree(&workspace, "feat");
    let fix = linked_worktree(&workspace, "fix");
    workspace.worktrees.extend([feat.clone(), fix.clone()]);
    workspace
        .custom_worktree_names
        .insert(feat.id().clone(), "Checkout".to_owned());
    let (_directory, mut store) = store_holding(&workspace);

    let discarded = store.replace_worktrees(
        vec![main],
        &ProjectId::new("/repos/demo"),
        &BTreeSet::from([fix.id().clone()]),
    );

    assert_eq!(discarded, Some(vec![feat.id().clone()]));
    let left: Vec<&Path> = store
        .workspace()
        .worktrees
        .iter()
        .map(Worktree::folder)
        .collect();
    assert_eq!(left, [Path::new("/repos/demo"), Path::new("/repos/fix")]);
    assert!(store.workspace().custom_worktree_names.is_empty());
}

#[test]
fn a_worktree_under_removal_keeps_its_port_block_after_git_drops_its_record() {
    let (mut workspace, _) = consistent_workspace();
    let main = workspace.worktrees[0].clone();
    let fix = linked_worktree(&workspace, "fix");
    workspace.worktrees.push(fix.clone());
    workspace.port_blocks.insert(fix.id().clone(), 4);
    let (_directory, mut store) = store_holding(&workspace);

    store.replace_worktrees(
        vec![main.clone()],
        &ProjectId::new("/repos/demo"),
        &BTreeSet::from([fix.id().clone()]),
    );
    assert_eq!(store.workspace().port_blocks.get(fix.id()), Some(&4));

    store.replace_worktrees(vec![main], &ProjectId::new("/repos/demo"), &BTreeSet::new());
    assert_eq!(store.workspace().port_blocks.get(fix.id()), None);
}

/// The demo project's store, its main worktree and a linked one, `fix`.
fn store_with_main_and_fix() -> (TempDir, WorkspaceStore, Worktree, Worktree) {
    let (workspace, _) = consistent_workspace();
    let main = workspace.worktrees[0].clone();
    let fix = linked_worktree(&workspace, "fix");
    let (directory, mut store) = store_holding(&workspace);
    let listed = vec![main.clone(), fix.clone()];
    store.replace_worktrees(listed, &ProjectId::new("/repos/demo"), &BTreeSet::new());
    (directory, store, main, fix)
}

/// The same, `fix`'s removal running on past a record git has dropped.
fn store_removing_fix() -> (TempDir, WorkspaceStore, Worktree, Worktree) {
    let (directory, mut store, main, fix) = store_with_main_and_fix();
    let removing = BTreeSet::from([fix.id().clone()]);
    store.replace_worktrees(
        vec![main.clone()],
        &ProjectId::new("/repos/demo"),
        &removing,
    );
    (directory, store, main, fix)
}

#[test]
fn a_worktree_listed_again_while_its_removals_hook_runs_takes_a_fresh_port_block() {
    let (_directory, mut store, main, fix) = store_removing_fix();
    let removing = BTreeSet::from([fix.id().clone()]);
    assert_eq!(store.workspace().port_blocks.get(fix.id()), Some(&1));

    store.replace_worktrees(
        vec![main, fix.clone()],
        &ProjectId::new("/repos/demo"),
        &removing,
    );

    assert_eq!(store.workspace().port_blocks.get(fix.id()), Some(&2));
}

#[test]
fn a_removals_hook_keeps_its_port_block_from_every_other_worktree_until_it_ends() {
    let (_directory, mut store, main, fix) = store_removing_fix();
    let demo = &ProjectId::new("/repos/demo");
    let removing = BTreeSet::from([fix.id().clone()]);
    let next = linked_worktree(store.workspace(), "next");
    let later = linked_worktree(store.workspace(), "later");
    let listed = vec![main, fix];
    store.replace_worktrees(listed.clone(), demo, &removing);

    let mut with_next = listed;
    with_next.push(next.clone());
    store.replace_worktrees(with_next.clone(), demo, &removing);
    assert_eq!(store.workspace().port_blocks.get(next.id()), Some(&3));

    store.replace_worktrees(with_next.clone(), demo, &BTreeSet::new());
    with_next.push(later.clone());
    store.replace_worktrees(with_next, demo, &BTreeSet::new());
    assert_eq!(store.workspace().port_blocks.get(later.id()), Some(&1));
}

#[test]
fn a_removed_project_frees_the_port_block_its_removals_hook_held() {
    let (_directory, mut store, main, fix) = store_removing_fix();
    let removing = BTreeSet::from([fix.id().clone()]);
    store.replace_worktrees(vec![main, fix], &ProjectId::new("/repos/demo"), &removing);

    store.remove_project(&ProjectId::new("/repos/demo"));
    let again = &ProjectId::new("/repos/again");
    store.add_project(again, None);
    let listed = ["a", "b"].map(|branch| {
        let folder = again.join(branch);
        Worktree::new(&folder, again.clone(), "a".to_owned())
    });
    let second = listed[1].id().clone();
    store.replace_worktrees(listed.to_vec(), again, &BTreeSet::new());

    assert_eq!(store.workspace().port_blocks.get(&second), Some(&1));
}

#[test]
fn a_creation_date_once_read_survives_a_listing_that_could_not_read_it() {
    let (mut workspace, _) = consistent_workspace();
    let date = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000);
    workspace.worktrees[0].created_at = Some(date);
    let mut listed = workspace.worktrees[0].clone();
    listed.created_at = None;
    listed.head = "c".to_owned();
    let (_directory, mut store) = store_holding(&workspace);

    store.replace_worktrees(
        vec![listed],
        &ProjectId::new("/repos/demo"),
        &BTreeSet::new(),
    );

    assert_eq!(store.workspace().worktrees[0].created_at, Some(date));
    assert_eq!(store.workspace().worktrees[0].head, "c");
}

#[test]
fn a_refresh_landing_after_its_project_was_removed_brings_nothing_back() {
    let (workspace, _) = consistent_workspace();
    let main = workspace.worktrees[0].clone();
    let demo = &ProjectId::new("/repos/demo");
    let (_directory, mut store) = store_holding(&workspace);
    store.remove_project(demo);

    store.replace_worktrees(vec![main], demo, &BTreeSet::new());

    assert!(store.workspace().worktrees.is_empty());
}

#[test]
fn a_refresh_with_nothing_new_leaves_the_workspace_as_it_was_and_a_fresh_date_wins() {
    let (mut workspace, _) = consistent_workspace();
    let date = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000);
    workspace.worktrees[0].created_at = Some(date);
    let dated = workspace.worktrees[0].clone();
    let demo = &ProjectId::new("/repos/demo");
    let other = &ProjectId::new("/repos/other");
    let (_directory, mut store) = store_holding(&workspace);
    store.add_project(other, None);
    let others = Worktree::new(other, other.clone(), "c".to_owned());
    store.replace_worktrees(vec![others], other, &BTreeSet::new());
    let before = store.workspace().clone();

    let mut undated = dated.clone();
    undated.created_at = None;
    for listed in [dated.clone(), undated] {
        store.replace_worktrees(vec![listed], demo, &BTreeSet::new());
        assert_eq!(*store.workspace(), before);
    }

    let mut made_again = dated;
    made_again.created_at = Some(date + std::time::Duration::from_secs(60));
    store.replace_worktrees(vec![made_again.clone()], demo, &BTreeSet::new());
    assert_eq!(
        store
            .workspace()
            .worktree(&WorktreeId::new(demo))
            .unwrap()
            .created_at,
        made_again.created_at
    );
}

#[test]
fn a_refresh_keeps_the_tabs_of_a_worktree_still_listed_or_listed_by_another_project() {
    let (mut workspace, tab) = consistent_workspace();
    let mut moved_on = workspace.worktrees[0].clone();
    moved_on.head = "moved".to_owned();
    let copy = Project::new(Path::new("/repos/copy"));
    let mut listed_again = workspace.worktrees[0].clone();
    listed_again.project_id = copy.id().clone();
    workspace.projects.push(copy);
    workspace.worktrees.push(listed_again);
    let (_directory, mut store) = store_holding(&workspace);
    let demo = &ProjectId::new("/repos/demo");

    store.replace_worktrees(vec![moved_on.clone()], demo, &BTreeSet::new());
    let discarded =
        store.replace_worktrees(vec![], &ProjectId::new("/repos/copy"), &BTreeSet::new());

    assert_eq!(discarded, Some(Vec::new()));
    assert_eq!(store.workspace().worktrees, [moved_on]);
    assert_eq!(store.workspace().tabs, [tab]);
}

#[test]
fn a_freed_port_block_goes_to_the_next_worktree_and_moves_no_other() {
    let (_directory, mut store, _, fix) = store_with_main_and_fix();
    let next = linked_worktree(store.workspace(), "next");
    let demo = &ProjectId::new("/repos/demo");

    store.replace_worktrees(vec![fix.clone()], demo, &BTreeSet::new());
    store.replace_worktrees(vec![fix.clone(), next.clone()], demo, &BTreeSet::new());

    assert_eq!(store.workspace().port_of(fix.id()), Some(3010));
    assert_eq!(store.workspace().port_of(next.id()), Some(3000));
}

#[test]
fn a_new_start_or_size_moves_each_worktrees_ports_and_keeps_its_place() {
    let (_directory, mut store, main, fix) = store_with_main_and_fix();
    let ports = |store: &WorkspaceStore| [&main, &fix].map(|it| store.workspace().port_of(it.id()));

    store.set_port_block_start(4000);
    store.set_port_block_size(100);
    assert_eq!(ports(&store), [Some(4000), Some(4100)]);

    store.set_port_block_size(10);
    store.set_port_block_start(65_520);
    assert_eq!(ports(&store), [Some(65_520), None]);

    store.set_port_block_start(3000);
    assert_eq!(ports(&store), [Some(3000), Some(3010)]);
}

#[test]
fn a_worktree_with_no_port_takes_the_first_block_that_is_freed_or_that_settings_make_room_for() {
    let (_directory, mut store, main, fix) = store_with_main_and_fix();
    let demo = &ProjectId::new("/repos/demo");
    store.set_port_block_start(65_526);
    assert_eq!(store.workspace().port_of(fix.id()), None);

    store.replace_worktrees(vec![fix.clone()], demo, &BTreeSet::new());
    assert_eq!(store.workspace().port_of(fix.id()), Some(65_526));

    store.replace_worktrees(vec![fix, main.clone()], demo, &BTreeSet::new());
    assert_eq!(store.workspace().port_of(main.id()), None);
    store.set_port_block_size(5);
    assert_eq!(store.workspace().port_of(main.id()), Some(65_531));

    let second = &ProjectId::new("/repos/second");
    let seconds_main = Worktree::new(second, second.clone(), "b".to_owned());
    let its_id = seconds_main.id().clone();
    store.add_project(second, None);
    store.replace_worktrees(vec![seconds_main], second, &BTreeSet::new());
    assert_eq!(store.workspace().port_of(&its_id), None);
    store.remove_project(demo);
    assert_eq!(store.workspace().port_of(&its_id), Some(65_526));
}

#[test]
fn selecting_a_worktree_a_refresh_dropped_changes_nothing() {
    let (workspace, _) = consistent_workspace();
    let (_directory, mut store) = store_holding(&workspace);
    let main = workspace.worktrees[0].id().clone();

    store.select_worktree(Some(&WorktreeId::new("/repos/gone")));
    assert_eq!(store.workspace().selected_worktree_id, Some(main));
    store.select_worktree(None);
    assert_eq!(store.workspace().selected_worktree_id, None);
}

#[test]
fn a_custom_name_is_one_line_with_its_spaces_and_a_blank_one_hands_back_to_the_branch() {
    let (workspace, _) = consistent_workspace();
    let id = workspace.worktrees[0].id().clone();
    let (_directory, mut store) = store_holding(&workspace);

    for (typed, kept) in [
        ("  Checkout\r\n\nflow ", "Checkout flow"),
        (" Checkout   flow ", "Checkout   flow"),
    ] {
        store.set_custom_name(&id, Some(typed));
        let names = &store.workspace().custom_worktree_names;
        assert_eq!(names.get(&id).map(String::as_str), Some(kept));
    }
    store.set_custom_name(&id, Some(" \n"));
    assert!(store.workspace().custom_worktree_names.is_empty());
}

#[test]
fn the_projects_own_checkout_is_never_hidden_and_a_linked_one_hides_and_shows() {
    let (mut workspace, _) = consistent_workspace();
    let feat = linked_worktree(&workspace, "feat");
    workspace.worktrees.push(feat.clone());
    let main = workspace.worktrees[0].id().clone();
    let (_directory, mut store) = store_holding(&workspace);

    store.set_hidden(&main, true);
    store.set_hidden(feat.id(), true);
    assert_eq!(
        store.workspace().hidden_worktree_ids,
        BTreeSet::from([feat.id().clone()])
    );
    store.set_hidden(feat.id(), false);
    assert!(store.workspace().hidden_worktree_ids.is_empty());
}

#[test]
fn a_listed_worktree_whose_folder_is_not_utf8_is_left_out_so_the_state_still_saves() {
    use std::os::unix::ffi::OsStrExt as _;
    let (workspace, _) = consistent_workspace();
    let main = workspace.worktrees[0].clone();
    let project = workspace.projects[0].id().clone();
    let folder = Path::new(std::ffi::OsStr::from_bytes(b"/repos/feat-\xff"));
    let odd = Worktree::new(folder, project, "b".to_owned());
    let (_directory, mut store) = store_holding(&workspace);

    store.replace_worktrees(
        vec![main, odd],
        &ProjectId::new("/repos/demo"),
        &BTreeSet::new(),
    );

    store.save().unwrap();
    assert!(
        store
            .workspace()
            .worktree(&WorktreeId::new(folder))
            .is_none()
    );
}

#[test]
fn a_worktree_of_a_project_whose_folder_is_not_utf8_is_left_out_so_the_state_still_saves() {
    use std::os::unix::ffi::OsStrExt as _;
    let (workspace, _) = consistent_workspace();
    let (_directory, mut store) = store_holding(&workspace);
    let project = &ProjectId::new(std::ffi::OsStr::from_bytes(b"/repos/caf\xe9"));
    let folder = Path::new("/repos/linked");
    store.add_project(project, None);
    let linked = Worktree::new(folder, project.clone(), "a".to_owned());

    store.replace_worktrees(vec![linked], project, &BTreeSet::new());

    store.save().unwrap();
    assert!(
        store
            .workspace()
            .worktree(&WorktreeId::new(folder))
            .is_none()
    );
}

#[test]
fn a_tab_split_a_hundred_deep_loads_as_it_was_saved() {
    let (_directory, file) = scratch_state_file(DEMO_STATE);
    let (mut store, _) = store_at(&file);
    let project = ProjectId::new("/repos/demo");
    let main = Worktree::new(Path::new("/repos/demo"), project.clone(), "abc".to_owned());
    let id = main.id().clone();
    store.replace_worktrees(vec![main], &project, &Default::default());
    let tab = store.open_tab(&id, None, None).unwrap().id;
    for step in 0..100 {
        let axis = [SplitAxis::Horizontal, SplitAxis::Vertical][step % 2];
        store.split_focused_pane(tab, axis).unwrap();
    }
    store.save().unwrap();

    let (loaded, error) = store_at(&file);

    assert!(error.is_none(), "{error:?}");
    assert_eq!(loaded.workspace().tab(tab), store.workspace().tab(tab));
}
