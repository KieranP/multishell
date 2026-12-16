//! The workspace as the state file holds it: loaded at launch, saved off the
//! UI thread after each change, and once more in place at quit.

use std::time::Instant;

use gpui::{App, AppContext, Global};
use multishell_core::model::workspace::Workspace as SavedWorkspace;
use multishell_core::store::{LoadError, SaveError, StateFile, WorkspaceStore};
use multishell_daemon::StatePaths;

use crate::alert_words;
use crate::app::log_error;
use crate::debug_tools::note_state_save;
use crate::workspace::alert;

pub(crate) struct WorkspaceState {
    store: WorkspaceStore,
}

impl Global for WorkspaceState {}

/// Apart from the store, whose every change its watchers settle the window on.
#[derive(Default)]
struct SaveOutcomes {
    /// Until a save lands: every change saves, and each would say it again.
    has_told_of_failure: bool,
}

impl Global for SaveOutcomes {}

struct YieldsToRunningCopy;

impl Global for YieldsToRunningCopy {}

/// Another copy of this build is running on the same state file, so this one
/// saves nothing and starts no shell; see Docs/design/state-and-store.md.
pub(crate) fn yield_to_running_copy(cx: &mut App) {
    cx.set_global(YieldsToRunningCopy);
}

pub(crate) fn yields_to_running_copy(cx: &App) -> bool {
    cx.has_global::<YieldsToRunningCopy>()
}

/// This build's state file, as rust-port.md says which. With no home folder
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
    let scrolls = crate::files::file_tab_scrolls(cx);
    let store = &mut cx.global_mut::<WorkspaceState>().store;
    store.set_file_tab_scrolls(&scrolls);
    if let Err(error) = store.save() {
        log_error("saving the state file at quit", &error);
    }
}

/// `None` where `load` found no state file to keep.
pub(crate) fn saved_workspace(cx: &App) -> Option<&SavedWorkspace> {
    cx.try_global::<WorkspaceState>()
        .map(|state| state.store.workspace())
}

/// Runs `change` on the store and saves what it left, in the order changes
/// were made; `None` where there is no store.
pub(crate) fn change<R>(cx: &mut App, change: impl FnOnce(&mut WorkspaceStore) -> R) -> Option<R> {
    if !cx.has_global::<WorkspaceState>() {
        return None;
    }
    let store = &mut cx.global_mut::<WorkspaceState>().store;
    let changed = change(store);
    let save = store.prepare_save();
    if let Some(save) = save.filter(|_| !yields_to_running_copy(cx)) {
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
    cx.refresh_windows();
    Some(changed)
}

fn hear_save(saved: &Result<(), SaveError>, cx: &mut App) {
    let outcomes = cx.default_global::<SaveOutcomes>();
    let had_told = std::mem::replace(&mut outcomes.has_told_of_failure, saved.is_err());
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

#[cfg(test)]
pub(crate) fn set_store_for_test(store: WorkspaceStore, cx: &mut App) {
    cx.set_global(WorkspaceState { store });
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use gpui::TestAppContext;
    use multishell_core::model::worktree::Worktree;

    use super::*;

    #[test]
    fn a_save_that_fails_is_told_once_until_one_lands() {
        let folder = tempfile::tempdir().unwrap();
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
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("state.json");
        let repository = Path::new("/repos/widgets");
        let (mut store, _) = WorkspaceStore::restored_from(StateFile::new(file.clone()));
        store.add_project(repository, None);
        let main = Worktree::new(repository, repository.to_path_buf(), "abc".to_owned());
        store.replace_worktrees(vec![main], repository, &Default::default());
        store.select_worktree(Some(repository));
        store.open_all_changes_tab(repository).unwrap();
        store.save().unwrap();

        let (launched, error) = store_at_launch(StateFile::new(file));

        assert!(error.is_none());
        assert_eq!(launched.workspace().selected_worktree_id, None);
        assert_eq!(launched.workspace().all_changes_tabs.len(), 1);
    }

    #[test]
    fn a_copy_beside_the_running_one_saves_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("state.json");
        let (store, _) = WorkspaceStore::restored_from(StateFile::new(file.clone()));
        let cx = TestAppContext::single();
        cx.update(|cx| {
            set_store_for_test(store, cx);
            yield_to_running_copy(cx);
            change(cx, |store| store.set_theme_id("nord"));
        });
        cx.run_until_parked();
        assert!(!file.exists());
    }
}
