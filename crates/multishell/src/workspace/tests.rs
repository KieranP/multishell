#[cfg(target_os = "macos")]
mod activating_clicks;
mod background_output;
mod board_cards;
mod clicked_files;
mod closing_and_quitting;
mod covered_panes;
mod early_exits;
mod editors;
mod empty_worktrees;
mod field_colors;
mod find_bars;
mod git_reads_behind;
mod keyboard_navigation;
mod keyed;
mod lit_buttons;
mod missing_folders;
mod moving_glyphs;
mod no_selection;
mod notifications;
mod pane_keyboard;
mod pane_links;
mod pane_mouse;
mod pane_starts;
mod presentations;
mod project_drops;
mod quick_stats;
#[cfg(target_os = "macos")]
mod rendered_pages;
mod reported_states;
mod review_rows;
mod row_badges;
mod screen_reader;
mod searches;
mod sheets;
mod sidebar_reveals;
mod sidebar_width;
mod splits_and_drags;
mod status_bursts;
mod switcher_files;
mod switcher_panel;
mod tab_drags;
mod tab_renames;
mod tab_strip_drawing;
mod title_bar;
mod trust_question;
mod turning_from_a_field;
mod turning_to_worktrees;
mod unsafe_paste;
mod window_keybinds;
mod worktree_menu;
mod worktree_renames;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{
    AppContext, MouseButton, MouseDownEvent, TestAppContext, VisualTestContext, WindowHandle,
};
use multishell_core::model::tabs::TerminalTab;
use multishell_core::model::worktree::Worktree;
use multishell_core::shared::layout::{SplitAxis, TabPlacement};
use multishell_core::store::WorkspaceStore;
use multishell_daemon::{SessionState, SessionSummary, SessionUpdate};
use multishell_git::WorktreeStatus;
use multishell_platform::beeps_for_test;
use multishell_test_support::scratch::scratch_dir;
use multishell_ui::appearance::set_default_appearance_for_test;
use tempfile::TempDir;

use super::*;
use crate::git_state;
use crate::quick_switcher::SwitcherTarget;
use crate::terminal::TerminalPane;
use crate::workspace_state::change;
use crate::worktrees::lose_folder_for_test;

pub(crate) const REPOSITORY: &str = "/repos/demo";

pub(crate) const FEATURE: &str = "/repos/feature";

fn listed(with_feature: bool) -> Vec<Worktree> {
    let repository = &ProjectId::new(REPOSITORY);
    let mut worktrees = vec![Worktree::new(
        repository,
        repository.clone(),
        "main".to_owned(),
    )];
    if with_feature {
        worktrees.push(Worktree::new(
            Path::new(FEATURE),
            repository.clone(),
            "feat".to_owned(),
        ));
    }
    worktrees
}

pub(crate) fn store_with_one_project() -> (TempDir, WorkspaceStore) {
    store_with_a_project_on(None)
}

/// The tab is in the project's own folder.
pub(crate) fn store_with_a_tab() -> (TempDir, WorkspaceStore, TerminalTab) {
    let (folder, mut store) = store_with_one_project();
    let tab = store
        .open_tab(&WorktreeId::new(REPOSITORY), None, None)
        .unwrap();
    (folder, store, tab)
}

pub(crate) fn store_with_a_project_on(host: Option<&str>) -> (TempDir, WorkspaceStore) {
    let (folder, mut store) = crate::workspace_state::empty_store_for_test();
    store.add_project(Path::new(REPOSITORY), host);
    store.replace_worktrees(listed(true), &ProjectId::new(REPOSITORY), &BTreeSet::new());
    (folder, store)
}

pub(crate) fn window_over(store: WorkspaceStore) -> (TestAppContext, WindowHandle<Workspace>) {
    let mut cx = TestAppContext::single();
    let window = open_window_over(store, &mut cx);
    (cx, window)
}

/// With the keyboard, and settled.
fn active_window_over(store: WorkspaceStore) -> (VisualTestContext, WindowHandle<Workspace>) {
    let (cx, window) = window_over(store);
    (activated(cx, window), window)
}

/// `window` given the keyboard, and settled.
pub(crate) fn activated(
    mut cx: TestAppContext,
    window: WindowHandle<Workspace>,
) -> VisualTestContext {
    window
        .update(&mut cx, |_, window, _| window.activate_window())
        .unwrap();
    let visual = VisualTestContext::from_window(window.into(), &cx);
    visual.run_until_parked();
    visual
}

fn open_window_over(store: WorkspaceStore, cx: &mut TestAppContext) -> WindowHandle<Workspace> {
    cx.update(|cx| crate::workspace_state::set_store_for_test(store, cx));
    show_window_in(cx)
}

/// Over the store `cx` already has.
pub(crate) fn show_window_in(cx: &mut TestAppContext) -> WindowHandle<Workspace> {
    show_window_with_home(scratch_dir("workspace").path(), cx)
}

pub(crate) fn update_pane<R>(
    window: WindowHandle<Workspace>,
    pane: PaneId,
    cx: &mut impl AppContext,
    act: impl FnOnce(&mut TerminalPane, &mut Window, &mut Context<TerminalPane>) -> R,
) -> R {
    window
        .update(cx, |workspace, window, cx| {
            let pane = workspace.panes().read(cx).pane(pane).unwrap().clone();
            pane.update(cx, |pane, cx| act(pane, window, cx))
        })
        .unwrap()
}

pub(crate) fn hear_summary_in(
    window: WindowHandle<Workspace>,
    pane: PaneId,
    summary: SessionSummary,
    cx: &mut impl AppContext,
) {
    update_pane(window, pane, cx, |pane, _, cx| {
        pane.apply_for_test(vec![SessionUpdate::Changed(summary)], cx);
    });
}

pub(crate) fn has_keyboard(
    window: WindowHandle<Workspace>,
    pane: PaneId,
    cx: &mut impl AppContext,
) -> bool {
    update_pane(window, pane, cx, |pane, window, cx| {
        pane.focus_handle(cx).is_focused(window)
    })
}

/// Its terminals read Ghostty's configuration under `home`.
fn show_window_with_home(home: &Path, cx: &mut TestAppContext) -> WindowHandle<Workspace> {
    cx.update(|cx| {
        crate::terminal::init_for_test(home, cx);
        cx.set_global(crate::app::control_words());
        set_default_appearance_for_test(cx);
    });
    cx.add_window(Workspace::new)
}

fn sheet_kind(
    window: WindowHandle<Workspace>,
    cx: &mut VisualTestContext,
) -> Option<PresentationKind> {
    window
        .update(cx, |workspace, _, _| {
            workspace.sheet.as_ref().map(|sheet| sheet.kind)
        })
        .unwrap()
}

fn status_with_insertions(insertions: usize) -> WorktreeStatus {
    WorktreeStatus {
        insertions,
        changed_files: 1,
        ..Default::default()
    }
}

pub(crate) fn double_click(position: gpui::Point<Pixels>, cx: &mut VisualTestContext) {
    for click_count in [1, 2] {
        cx.simulate_event(MouseDownEvent {
            position,
            button: MouseButton::Left,
            modifiers: gpui::Modifiers::none(),
            click_count,
            first_mouse: false,
        });
        cx.simulate_event(gpui::MouseUpEvent {
            position,
            button: MouseButton::Left,
            modifiers: gpui::Modifiers::none(),
            click_count,
        });
    }
    cx.run_until_parked();
}
