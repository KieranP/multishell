//! Which page the panel shows, and what a menu item, a glyph or a badge does
//! to that. See docs/design/files/panel.md.

use gpui::App;
use multishell_core::model::settings::ChangeScope;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::files_panel::FilesPanelMode;

use super::FilesPanel;
use super::panel_page::{OfferedPages, PanelPage};
use crate::services;
use crate::workspace::{with_open_workspace, worktree_in_view};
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
    let has_worktree = worktree_in_view(cx).is_some();
    OfferedPages {
        pull_request: has_worktree && services::offers_pull_request_page(cx),
        ci_runs: has_worktree && services::offers_ci_page(cx),
    }
}

/// Whether the panel shows after a View menu pane item for `asked`, and its
/// page: one showing that page shuts, as does any with no worktree in view.
fn pane_toggled(
    shows: bool,
    shown: PanelPage,
    asked: PanelPage,
    has_worktree: bool,
) -> (bool, PanelPage) {
    if !has_worktree || (shows && shown == asked) {
        return (false, shown);
    }
    (true, asked)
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
    // A shortcut runs while its window is lent out to dispatch it.
    cx.defer(|cx| {
        with_open_workspace(cx, |workspace, window, cx| {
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
    let worktree = worktree.clone();
    // A click runs while its window is lent out to dispatch it.
    cx.defer(move |cx| {
        with_open_workspace(cx, |workspace, _, cx| {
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
    use std::path::Path;

    use gpui::TestAppContext;

    use super::*;

    #[test]
    fn a_pane_item_opens_the_shut_panel_on_its_page() {
        assert_eq!(
            pane_toggled(false, PanelPage::Files, PanelPage::Changes, true),
            (true, PanelPage::Changes)
        );
    }

    #[test]
    fn a_pane_item_turns_the_open_panel_to_its_page() {
        assert_eq!(
            pane_toggled(true, PanelPage::Files, PanelPage::Search, true),
            (true, PanelPage::Search)
        );
    }

    #[test]
    fn a_pane_item_shuts_the_panel_showing_its_page_and_keeps_the_page() {
        assert_eq!(
            pane_toggled(true, PanelPage::Files, PanelPage::Files, true),
            (false, PanelPage::Files)
        );
    }

    #[test]
    fn a_pane_item_with_no_worktree_in_view_shuts_the_panel() {
        assert_eq!(
            pane_toggled(false, PanelPage::Files, PanelPage::Changes, false),
            (false, PanelPage::Files)
        );
    }

    #[test]
    fn the_git_badge_opens_the_panel_on_changes_under_modified() {
        let (_folder, mut store) = crate::workspace_state::empty_store_for_test();
        let repository = Path::new("/repos/demo");
        crate::workspace_state::add_project_for_test(&mut store, repository, None, &[]);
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

    #[test]
    fn the_services_pages_are_kept_for_a_project_not_scanned_yet() {
        let (_folder, mut store) = crate::workspace_state::empty_store_for_test();
        let repository = Path::new("/repos/added");
        crate::workspace_state::add_project_for_test(&mut store, repository, None, &[]);
        store.select_worktree(Some(&WorktreeId::new(repository)));
        let cx = TestAppContext::single();
        cx.update(|cx| {
            crate::workspace_state::set_store_for_test(store, cx);
            services::hear_tools(services::EVERY_TOOL, cx);
            for (mode, page) in [
                (FilesPanelMode::PullRequest, PanelPage::PullRequest),
                (FilesPanelMode::CiRuns, PanelPage::CiRuns),
            ] {
                change(cx, |store| store.set_files_panel_mode(mode));
                assert_eq!(saved_page(cx), page);
            }
        });
    }
}
