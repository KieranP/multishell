//! The workspace as the state file holds it: loaded at launch, saved off the
//! UI thread after each change, and once more in place at quit.

use gpui::{App, AppContext, Global};
use multishell_core::model::workspace::Workspace as SavedWorkspace;
use multishell_core::store::{StateFile, WorkspaceStore};
use multishell_daemon::StatePaths;

use crate::app::log_error;

pub(crate) struct WorkspaceState {
    store: WorkspaceStore,
}

impl Global for WorkspaceState {}

/// This build's state file, as rust-port.md says which. With no home folder
/// there is none, and the app runs with nothing saved.
pub(crate) fn load(cx: &mut App) {
    let Some(paths) = StatePaths::for_this_build() else {
        return log_error("finding the state file", &"there is no home folder");
    };
    let (store, error) = WorkspaceStore::restored_from(StateFile::new(paths.state_file()));
    if let Some(error) = error {
        log_error("reading the state file", &error);
    }
    cx.set_global(WorkspaceState { store });
    cx.on_app_quit(|cx| {
        let scrolls = crate::files::file_tab_scrolls(cx);
        let store = &mut cx.global_mut::<WorkspaceState>().store;
        store.set_file_tab_scrolls(&scrolls);
        if let Err(error) = store.save() {
            log_error("saving the state file at quit", &error);
        }
        async {}
    })
    .detach();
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
    if let Some(save) = store.prepare_save() {
        cx.background_spawn(async move {
            if let Err(error) = save.write() {
                log_error("saving the state file", &error);
            }
        })
        .detach();
    }
    cx.refresh_windows();
    Some(changed)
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
