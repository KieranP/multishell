//! The workspace as the state file holds it: loaded at launch, saved off the
//! UI thread once a burst of changes pauses, and once more in place at quit.

use std::time::Instant;

use gpui::{App, AppContext, Global, Task};
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::settings::ProjectSettings;
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::{Worktree, WorktreeId, WorktreeRowId};
use multishell_core::store::{LoadError, SaveError, StateFile, WorkspaceSave, WorkspaceStore};
use multishell_daemon::StatePaths;

use crate::app::log_error;
use crate::debug_tools::note_state_save;
use crate::dialogs::alert_words;
use crate::dialogs::alerts::alert;
use crate::owed_save::once_changes_pause;

pub(crate) struct WorkspaceState {
    store: WorkspaceStore,
}

impl Global for WorkspaceState {}

/// Apart from the store, whose every change its watchers settle the window on.
#[derive(Default)]
struct Saving {
    owed: Option<Task<()>>,
    /// Until a save lands: every burst saves, and each would say it again.
    has_told_of_failure: bool,
}

impl Global for Saving {}

struct YieldsToRunningCopy;

impl Global for YieldsToRunningCopy {}

/// Another copy of this build is running on the same state file, so this one
/// saves nothing and starts no shell; see docs/design/state-and-store.md.
pub(crate) fn yield_to_running_copy(cx: &mut App) {
    cx.set_global(YieldsToRunningCopy);
}

pub(crate) fn yields_to_running_copy(cx: &App) -> bool {
    cx.has_global::<YieldsToRunningCopy>()
}

/// This build's state file, as docs/develop/state-on-disk.md says which. With no home folder
/// there is none, and the app runs with nothing saved.
pub(crate) fn load(cx: &mut App) {
    let Some(paths) = StatePaths::for_this_build() else {
        return log_error("finding the state file", &"there is no home folder");
    };
    let (store, error) = store_at_launch(StateFile::new(paths.state_file()));
    if let Some(error) = error {
        log_error("reading the state file", &error);
        alert(&alert_words::state_not_loaded(&error), cx);
    }
    cx.set_global(WorkspaceState { store });
    cx.on_app_quit(|cx| {
        if !yields_to_running_copy(cx) {
            save_at_quit(cx);
        }
        async {}
    })
    .detach();
}

/// Nothing is selected, so no shell starts until the user picks a worktree;
/// the saved tabs open with that first click.
fn store_at_launch(file: StateFile) -> (WorkspaceStore, Option<LoadError>) {
    let (mut store, error) = WorkspaceStore::restored_from(file);
    store.select_worktree(None);
    (store, error)
}

fn save_at_quit(cx: &mut App) {
    crate::settings::save_unsaved_fields(cx);
    let scrolls = crate::files::file_tab_scrolls(cx);
    let all_changes_scrolls = crate::files::all_changes_scrolls(cx);
    let store = &mut cx.global_mut::<WorkspaceState>().store;
    store.set_file_tab_scrolls(&scrolls);
    store.set_all_changes_scrolls(&all_changes_scrolls);
    if let Err(error) = store.save() {
        log_error("saving the state file at quit", &error);
    }
}

/// `None` where `load` found no state file to keep.
pub(crate) fn saved_workspace(cx: &App) -> Option<&SavedWorkspace> {
    cx.try_global::<WorkspaceState>()
        .map(|state| state.store.workspace())
}

/// Whatever covers it or stands in its tabs' place. `workspace::uncovered_selected_worktree` is
/// `None` under a cover, and `workspace::worktree_in_view` during a stage too.
pub(crate) fn selected_worktree_id(cx: &App) -> Option<&WorktreeId> {
    saved_workspace(cx)?.selected_worktree_id.as_ref()
}

pub(crate) fn listed_worktree<'a>(id: &WorktreeId, cx: &'a App) -> Option<&'a Worktree> {
    saved_workspace(cx)?.worktree(id)
}

pub(crate) fn worktree_in_row<'a>(row: &WorktreeRowId, cx: &'a App) -> Option<&'a Worktree> {
    saved_workspace(cx)?.worktree_in_row(row)
}

pub(crate) fn is_worktree_listed(worktree: &WorktreeId, cx: &App) -> bool {
    listed_worktree(worktree, cx).is_some()
}

pub(crate) fn listed_project<'a>(id: &ProjectId, cx: &'a App) -> Option<&'a Project> {
    saved_workspace(cx)?.project(id)
}

pub(crate) fn is_project_listed(project: &ProjectId, cx: &App) -> bool {
    listed_project(project, cx).is_some()
}

/// Runs `change` on the store and owes a save of what it left; `None` where
/// there is no store.
pub(crate) fn change<R>(cx: &mut App, change: impl FnOnce(&mut WorkspaceStore) -> R) -> Option<R> {
    if !cx.has_global::<WorkspaceState>() {
        return None;
    }
    let store = &mut cx.global_mut::<WorkspaceState>().store;
    let changed = change(store);
    if let Some(save) = store.prepare_save() {
        let owed = once_changes_pause(|cx| write_off_the_ui_thread(save, cx), cx);
        cx.default_global::<Saving>().owed = Some(owed);
    }
    cx.refresh_windows();
    Some(changed)
}

/// Rewrites a project's settings and saves; one gone by then is left alone.
pub(crate) fn change_project_settings(
    project: &ProjectId,
    change_settings: impl FnOnce(&mut ProjectSettings),
    cx: &mut App,
) {
    let Some(mut settings) = listed_project(project, cx).map(|it| it.settings.clone()) else {
        return;
    };
    change_settings(&mut settings);
    change(cx, |store| store.set_project_settings(project, settings));
}

/// Whether this copy yields is asked here, as it may have been found out since
/// the change.
fn write_off_the_ui_thread(save: WorkspaceSave, cx: &mut App) {
    if yields_to_running_copy(cx) {
        return;
    }
    let writing = cx.background_spawn(async move {
        let started = Instant::now();
        let bytes_written = save.write()?;
        Ok((bytes_written, started.elapsed()))
    });
    cx.spawn(async move |cx| {
        let saved = writing.await;
        cx.update(|cx| {
            if let Ok((Some(bytes_written), duration)) = saved {
                note_state_save(duration, bytes_written, cx);
            }
            hear_save(&saved.map(drop), cx);
        });
    })
    .detach();
}

fn hear_save(saved: &Result<(), SaveError>, cx: &mut App) {
    let saving = cx.default_global::<Saving>();
    let had_told = std::mem::replace(&mut saving.has_told_of_failure, saved.is_err());
    let Err(error) = saved else { return };
    log_error("saving the state file", error);
    let Some(state) = cx.try_global::<WorkspaceState>().filter(|_| !had_told) else {
        return;
    };
    let words = alert_words::state_not_saved(error, state.store.state_file());
    alert(&words, cx);
}

/// As `change`, saving only where `change` says it changed something, for
/// what a pointer asks on every move or a focus reports on every click.
pub(crate) fn change_if_changed(
    cx: &mut App,
    change_store: impl FnOnce(&mut WorkspaceStore) -> bool,
) -> bool {
    if !cx.has_global::<WorkspaceState>() {
        return false;
    }
    let changed = change_store(&mut cx.global_mut::<WorkspaceState>().store);
    if changed {
        change(cx, |_| ());
    }
    changed
}

/// As `change_if_changed`, for what is mostly asked with nothing to change. Taking the store to
/// change it tells every watcher, changed or not, so `is_needed` is asked of a read first.
pub(crate) fn change_if_needed(
    cx: &mut App,
    is_needed: impl FnOnce(&SavedWorkspace) -> bool,
    change_store: impl FnOnce(&mut WorkspaceStore) -> bool,
) -> bool {
    saved_workspace(cx).is_some_and(is_needed) && change_if_changed(cx, change_store)
}

#[cfg(test)]
pub(crate) fn save_at_quit_for_test(cx: &mut App) {
    save_at_quit(cx);
}

/// With nothing in it, saved in the folder, which goes as the test drops it.
#[cfg(test)]
pub(crate) fn empty_store_for_test() -> (tempfile::TempDir, WorkspaceStore) {
    let folder = multishell_test_support::scratch::scratch_dir("workspace-state");
    let file = StateFile::new(folder.path().join("state.json"));
    let (store, _) = WorkspaceStore::restored_from(file);
    (folder, store)
}

/// Its main worktree, then `others`, each at a detached head.
#[cfg(test)]
pub(crate) fn add_project_for_test(
    store: &mut WorkspaceStore,
    project: &std::path::Path,
    host: Option<&str>,
    others: &[&str],
) {
    let id = ProjectId::new(project);
    store.add_project(project, host);
    let folders = std::iter::once(project).chain(others.iter().map(std::path::Path::new));
    let worktrees = folders
        .map(|folder| Worktree::new(folder, id.clone(), "main".to_owned()))
        .collect();
    store.replace_worktrees(worktrees, &id, &Default::default());
}

/// The worktree's project with it alone, on the branch and commit it has.
#[cfg(test)]
pub(crate) fn add_project_with_worktree_for_test(store: &mut WorkspaceStore, worktree: Worktree) {
    let project = worktree.project_id.clone();
    store.add_project(&project, None);
    store.replace_worktrees(vec![worktree], &project, &Default::default());
}

#[cfg(test)]
pub(crate) fn set_store_for_test(store: WorkspaceStore, cx: &mut App) {
    cx.set_global(WorkspaceState { store });
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use gpui::TestAppContext;
    use multishell_core::model::worktree::Worktree;
    use multishell_test_support::scratch::scratch_dir;

    use super::*;
    use crate::owed_save::{PAUSE_BEFORE_SAVE, count_saves_over_a_drag};

    #[test]
    fn a_save_that_fails_is_told_once_until_one_lands() {
        let folder = scratch_dir("workspace-state");
        let file = folder.path().join("state/state.json");
        let (store, _) = WorkspaceStore::restored_from(StateFile::new(file));
        let (mut cx, _window) = crate::workspace::tests::window_over(store);
        let fails = || Err(SaveError::Write(std::io::Error::other("disk full")));
        let hear = |cx: &mut TestAppContext, saved| cx.update(|cx| hear_save(&saved, cx));

        hear(&mut cx, fails());
        hear(&mut cx, fails());
        let (title, message) = cx.pending_prompt().unwrap();
        cx.simulate_prompt_answer("OK");
        cx.run_until_parked();
        let is_told_twice = cx.has_pending_prompt();
        hear(&mut cx, Ok(()));
        hear(&mut cx, fails());

        assert_eq!(title, "State is not being saved");
        assert!(message.ends_with("disk full"), "{message}");
        assert!(!is_told_twice);
        assert!(cx.has_pending_prompt());
    }

    #[test]
    fn a_launch_selects_nothing_and_keeps_the_tabs_for_the_first_click() {
        let folder = scratch_dir("workspace-state");
        let file = folder.path().join("state.json");
        let repository = Path::new("/repos/widgets");
        let (mut store, _) = WorkspaceStore::restored_from(StateFile::new(file.clone()));
        store.add_project(repository, None);
        let main = Worktree::new(repository, ProjectId::new(repository), "abc".to_owned());
        store.replace_worktrees(vec![main], &ProjectId::new(repository), &Default::default());
        store.select_worktree(Some(&WorktreeId::new(repository)));
        store
            .open_all_changes_tab(&WorktreeId::new(repository))
            .unwrap();
        store.save().unwrap();

        let (launched, error) = store_at_launch(StateFile::new(file));

        assert!(error.is_none());
        assert_eq!(launched.workspace().selected_worktree_id, None);
        assert_eq!(launched.workspace().all_changes_tabs.len(), 1);
    }

    fn scratch_store(file: &Path) -> TestAppContext {
        let (store, _) = WorkspaceStore::restored_from(StateFile::new(file.to_path_buf()));
        let cx = TestAppContext::single();
        cx.update(|cx| set_store_for_test(store, cx));
        cx
    }

    fn saved_theme(file: &Path) -> Option<String> {
        let saved = file.exists().then(|| StateFile::new(file.to_path_buf()));
        saved.map(|it| it.load().unwrap().appearance.theme_id)
    }

    #[test]
    fn a_drags_60_changes_are_one_save_of_what_it_left() {
        let folder = scratch_dir("workspace-state");
        let file = folder.path().join("state.json");
        let cx = scratch_store(&file);

        let saves = count_saves_over_a_drag(&file, &cx, |step, cx| {
            change(cx, |store| store.set_theme_id(&format!("step-{step}")));
        });

        assert_eq!(saves, 1);
        assert_eq!(saved_theme(&file).as_deref(), Some("step-60"));
    }

    #[test]
    fn a_state_file_that_cannot_be_written_is_told_once_over_two_bursts() {
        let folder = scratch_dir("workspace-state");
        let state = folder.path().join("state");
        let (store, _) = WorkspaceStore::restored_from(StateFile::new(state.join("state.json")));
        let (mut cx, _window) = crate::workspace::tests::window_over(store);
        cx.executor().advance_clock(PAUSE_BEFORE_SAVE);
        cx.run_until_parked();
        let _never_made = std::fs::remove_dir_all(&state);
        std::fs::write(&state, "").unwrap();
        let burst = |cx: &mut TestAppContext| {
            cx.update(|cx| change(cx, |store| store.set_theme_id("nord")));
            cx.executor().advance_clock(PAUSE_BEFORE_SAVE);
            cx.run_until_parked();
        };

        burst(&mut cx);
        let is_told = cx.has_pending_prompt();
        cx.simulate_prompt_answer("OK");
        burst(&mut cx);

        assert!(is_told);
        assert!(!cx.has_pending_prompt());
    }

    #[test]
    fn a_change_made_right_before_a_quit_is_in_the_file_the_quit_leaves() {
        let folder = scratch_dir("workspace-state");
        let file = folder.path().join("state.json");
        let cx = scratch_store(&file);

        cx.update(|cx| {
            change(cx, |store| store.set_theme_id("nord"));
            save_at_quit(cx);
        });

        assert_eq!(saved_theme(&file).as_deref(), Some("nord"));
    }

    #[test]
    fn a_save_owed_when_the_running_copy_is_found_is_never_made() {
        let folder = scratch_dir("workspace-state");
        let file = folder.path().join("state.json");
        let cx = scratch_store(&file);
        cx.update(|cx| {
            change(cx, |store| store.set_theme_id("nord"));
            yield_to_running_copy(cx);
            change(cx, |store| store.set_theme_id("dracula"));
        });
        cx.executor().advance_clock(PAUSE_BEFORE_SAVE);
        cx.run_until_parked();
        assert!(!file.exists());
    }
}
