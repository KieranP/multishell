//! Which page the panel shows, and what a menu item, a glyph or a badge does
//! to that. See docs/design/files/panel.md.

use gpui::App;
use multishell_core::model::settings::ChangeScope;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::files_panel::FilesPanelMode;

use super::FilesPanel;
use super::pane_toggle::{OfferedPages, PanelPage, pane_toggled};
use crate::services;
use crate::workspace::{workspace_window, worktree_in_view};
use crate::workspace_state::{change, saved_workspace};
use crate::worktrees::select_or_alert;

impl FilesPanel {
    /// The page the panel shows, `None` while it is shut.
    pub(super) fn shown_page(cx: &App) -> Option<PanelPage> {
        let workspace = saved_workspace(cx)?;
        workspace.shows_files_panel.then(|| saved_page(cx))
    }
}

/// The page kept for the panel, whether it shows or not.
pub(crate) fn saved_page(cx: &App) -> PanelPage {
    saved_workspace(cx).map_or(PanelPage::Files, |workspace| {
        PanelPage::of(workspace.files_panel_mode, offered_pages(cx))
    })
}

pub(super) fn offered_pages(cx: &App) -> OfferedPages {
    let worktree = worktree_in_view(cx).and_then(|id| saved_workspace(cx)?.worktree(id));
    worktree.map_or_else(OfferedPages::default, |it| OfferedPages {
        pull_request: services::offers_pull_request_page(&it.project_id, cx),
        ci_runs: services::offers_ci_page(&it.project_id, cx),
    })
}

/// The View menu's pane items, as `pane_toggled` decides; Search's hands its
/// field the keyboard.
pub(crate) fn toggle_pane(asked: PanelPage, cx: &mut App) {
    let Some(workspace) = saved_workspace(cx) else {
        return;
    };
    let (shows, page) = pane_toggled(
        workspace.shows_files_panel,
        saved_page(cx),
        asked,
        worktree_in_view(cx).is_some(),
    );
    change(cx, |store| {
        store.set_shows_files_panel(shows);
        if shows {
            store.set_files_panel_mode(page.mode());
        }
    });
    if !(shows && page == PanelPage::Search) {
        return;
    }
    let Some(handle) = workspace_window(cx) else {
        return;
    };
    // A shortcut runs while its window is lent out to dispatch it.
    cx.defer(move |cx| {
        let _closed = handle.update(cx, |workspace, window, cx| {
            let field = workspace.files_panel().read(cx).search_field.clone();
            field.update(cx, |field, cx| field.take_keyboard(window, cx));
        });
    });
}

/// A click on a worktree row's git badge: its worktree in view and the panel open on what the
/// badge counts, Changes under Modified. `false`, both left alone, where its folder is refused.
pub(crate) fn show_modified_files(worktree: &WorktreeId, cx: &mut App) -> bool {
    if !bring_into_view(worktree, cx) {
        return false;
    }
    change(cx, |store| {
        store.set_change_scope(ChangeScope::Modified);
        store.set_files_panel_mode(PanelPage::Changes.mode());
        store.set_shows_files_panel(true);
    });
    let Some(handle) = workspace_window(cx) else {
        return true;
    };
    let worktree = worktree.clone();
    // A click runs while its window is lent out to dispatch it.
    cx.defer(move |cx| {
        let _closed = handle.update(cx, |workspace, _, cx| {
            workspace.files_panel().update(cx, |panel, cx| {
                panel.clear_filter_of(&worktree, cx);
            });
        });
    });
    true
}

/// Selected only where it is not in view already, as a select opens a first tab. `false`
/// where its folder is refused, in an alert.
fn bring_into_view(worktree: &WorktreeId, cx: &mut App) -> bool {
    worktree_in_view(cx) == Some(worktree) || select_or_alert(worktree, cx)
}

fn show_panel_page(page: FilesPanelMode, cx: &mut App) {
    change(cx, |store| {
        store.set_files_panel_mode(page);
        store.set_shows_files_panel(true);
    });
}

/// `false`, the panel left as it was, where the worktree's folder is refused.
pub(crate) fn show_panel_page_of(
    worktree: &WorktreeId,
    page: FilesPanelMode,
    cx: &mut App,
) -> bool {
    let is_in_view = bring_into_view(worktree, cx);
    if is_in_view {
        show_panel_page(page, cx);
    }
    is_in_view
}

/// A page's glyph in the panel's header.
pub(super) fn set_page(page: PanelPage, cx: &mut App) {
    let saved = saved_workspace(cx).map(|it| it.files_panel_mode);
    if saved != Some(page.mode()) {
        change(cx, |store| store.set_files_panel_mode(page.mode()));
    }
}

/// The header's toggle: shows or shuts the panel on the page it last showed.
pub(super) fn toggle_panel(cx: &mut App) {
    let shows = saved_workspace(cx).is_some_and(|it| it.shows_files_panel);
    change(cx, |store| store.set_shows_files_panel(!shows));
}

#[cfg(test)]
mod tests {
    use multishell_core::model::project::ProjectId;
    use std::collections::BTreeSet;
    use std::path::Path;

    use gpui::TestAppContext;
    use multishell_core::model::worktree::Worktree;
    use multishell_core::store::{StateFile, WorkspaceStore};

    use super::*;

    #[test]
    fn the_git_badge_opens_the_panel_on_changes_under_modified() {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let repository = Path::new("/repos/demo");
        store.add_project(repository, None);
        let worktree = Worktree::new(repository, ProjectId::new(repository), "main".to_owned());
        store.replace_worktrees(
            vec![worktree],
            &ProjectId::new(repository),
            &BTreeSet::new(),
        );
        store.select_worktree(Some(&WorktreeId::new(repository)));
        store.set_change_scope(ChangeScope::Branch);
        store.set_shows_files_panel(false);
        let cx = TestAppContext::single();

        cx.update(|cx| {
            crate::workspace_state::set_store_for_test(store, cx);
            assert!(show_modified_files(&WorktreeId::new(repository), cx));
        });

        cx.update(|cx| {
            let workspace = saved_workspace(cx).unwrap();
            assert!(workspace.shows_files_panel);
            assert_eq!(workspace.files_panel_mode, FilesPanelMode::Changes);
            assert_eq!(workspace.change_scope, ChangeScope::Modified);
        });
    }
}
