use gpui::VisualTestContext;

use super::*;

fn shows_new_project_button(store: WorkspaceStore) -> bool {
    let (cx, window) = window_over(store);
    let mut cx = VisualTestContext::from_window(window.into(), &cx);
    cx.run_until_parked();
    window
        .update(&mut cx, |workspace, window, cx| {
            assert!(workspace.detail_body(window, cx).is_some());
        })
        .unwrap();
    cx.debug_bounds("placeholder-new-project").is_some()
}

#[test]
fn with_nothing_selected_new_project_is_offered_only_where_there_is_no_project() {
    let (_folder, mut store) = store_with_one_project();
    store.select_worktree(None);
    assert!(!shows_new_project_button(store));

    let folder = tempfile::tempdir().unwrap();
    let state_file = StateFile::new(folder.path().join("state.json"));
    let (empty, _) = WorkspaceStore::restored_from(state_file);
    assert!(shows_new_project_button(empty));
}
