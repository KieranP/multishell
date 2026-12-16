use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use multishell_core::model::tabs::TabId;
use multishell_core::model::worktree::Worktree;
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_core::store::{StateFile, WorkspaceStore};
use multishell_daemon::{DiffLine, LineKind};
use tempfile::TempDir;

use super::super::change_steps::BarRefusal;
use super::super::diff_rows::FileRows;
use super::super::notice::Notice;
use super::super::page_source::text_on_disk;
use super::*;
use crate::appearance::{Appearance, ui_font_family};
use crate::metrics::{DEFAULT_UI_FONT_SIZE, Metrics};
use crate::theme::default_theme;
use crate::workspace_state::{change, saved_workspace, set_store_for_test};

const REPOSITORY: &str = "/repos/demo";

pub(super) fn rows(lines: &[(LineKind, &str)]) -> FileRows {
    let lines: Vec<DiffLine> = lines
        .iter()
        .zip(1..)
        .map(|((kind, text), number)| {
            let old = (*kind != LineKind::Added).then_some(number);
            let new = (*kind != LineKind::Removed).then_some(number);
            DiffLine::new(*kind, old, new, text)
        })
        .collect();
    FileRows::build(&lines, false, false)
}

pub(super) fn edited_rows() -> FileRows {
    rows(&[
        (LineKind::Removed, "# Old"),
        (LineKind::Added, "# New"),
        (LineKind::Context, "points"),
    ])
}

pub(super) fn tab_showing<'a>(
    path: &str,
    shown: Shown,
    cx: &'a mut TestAppContext,
) -> (TempDir, Entity<FileTab>, &'a mut VisualTestContext) {
    let folder = tempfile::tempdir().unwrap();
    let repository = Path::new(REPOSITORY);
    let (mut store, _) =
        WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
    store.add_project(repository, None);
    let worktree = Worktree::new(repository, repository.to_path_buf(), "main".to_owned());
    store.replace_worktrees(vec![worktree], repository, &BTreeSet::new());
    cx.executor().allow_parking();
    cx.update(|cx| {
        set_store_for_test(store, cx);
        cx.set_global(Appearance {
            theme: default_theme(),
            metrics: Metrics::new(DEFAULT_UI_FONT_SIZE),
            ui_font_family: ui_font_family(cx),
        });
    });
    let (tab, cx) = cx.add_window_view(|_, cx| {
        let repository = repository.to_path_buf();
        let mut tab = FileTab::new(TabId::new(), repository, path.to_owned(), None, cx);
        tab.shown = shown;
        tab.set_width(900.0);
        tab
    });
    cx.simulate_resize(size(px(900.0), px(400.0)));
    cx.run_until_parked();
    (folder, tab, cx)
}

pub(super) fn choose(rendering: FileTabRendering, cx: &mut VisualTestContext) {
    cx.update(|_, cx| change(cx, |store| store.set_file_tab_rendering(rendering)));
    cx.run_until_parked();
}

fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let bounds = cx.debug_bounds(selector).unwrap();
    cx.simulate_click(bounds.center(), Modifiers::none());
    cx.run_until_parked();
}

#[test]
fn a_pages_text_is_the_files_own_without_what_was_removed() {
    assert_eq!(&*text_on_disk(&edited_rows()), "# New\npoints");
}

#[gpui::test]
fn only_a_markdown_or_svg_file_with_text_on_disk_offers_its_rendered_side(cx: &mut TestAppContext) {
    let text = || Shown::Text(Arc::new(edited_rows()));
    let removed = || Shown::Text(Arc::new(rows(&[(LineKind::Removed, "# Old")])));
    let cases = [
        ("README.md", text(), true),
        ("logo.SVG", text(), true),
        ("main.rs", text(), false),
        ("README.md", removed(), false),
        ("README.md", Shown::Notice(Notice::missing()), false),
        ("README.md", Shown::Nothing, false),
    ];
    for (path, shown, is_offered) in cases {
        let (_folder, _, cx) = tab_showing(path, shown, cx);
        let switch = cx.debug_bounds("segment Rendered");
        assert_eq!(switch.is_some(), is_offered, "{path}");
    }
}

#[gpui::test]
fn the_switch_shows_the_page_and_keeps_the_choice_with_the_settings(cx: &mut TestAppContext) {
    let shown = Shown::Text(Arc::new(edited_rows()));
    let (_folder, tab, cx) = tab_showing("README.md", shown, cx);
    let chosen = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| saved_workspace(cx).unwrap().file_tab_rendering)
    };
    let shows_page = |cx: &mut VisualTestContext| tab.read_with(cx, |tab, cx| tab.shows_page(cx));
    assert!(!shows_page(cx));

    click("segment Rendered", cx);
    assert_eq!(chosen(cx), FileTabRendering::Rendered);
    assert!(shows_page(cx));

    click("segment Source", cx);
    assert_eq!(chosen(cx), FileTabRendering::Source);
    assert!(!shows_page(cx));
}

#[gpui::test]
fn over_a_page_the_split_switch_takes_no_press_and_the_bar_keeps_its_places(
    cx: &mut TestAppContext,
) {
    let shown = Shown::Text(Arc::new(edited_rows()));
    let (_folder, _tab, cx) = tab_showing("README.md", shown, cx);
    let layout = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| saved_workspace(cx).unwrap().file_tab_layout)
    };
    let before = (cx.debug_bounds("segment Split"), layout(cx));
    assert!(before.0.is_some());

    choose(FileTabRendering::Rendered, cx);
    click("segment Split", cx);

    assert_eq!((cx.debug_bounds("segment Split"), layout(cx)), before);
}

#[gpui::test]
fn a_page_has_no_rows_to_step_through_or_select(cx: &mut TestAppContext) {
    let shown = Shown::Text(Arc::new(edited_rows()));
    let (_folder, tab, cx) = tab_showing("README.md", shown, cx);

    choose(FileTabRendering::Rendered, cx);

    let refusal = Some(BarRefusal::ShowsRenderedPage);
    tab.update(cx, |tab, cx| {
        tab.select_all(cx);
        assert_eq!(tab.refusal_to_step(CycleDirection::Next, cx), refusal);
        assert_eq!(tab.step_ends(cx), (false, false));
        assert!(tab.shown_selection(cx).is_none());
    });
}

#[gpui::test]
fn a_page_in_the_browser_takes_no_find_and_the_one_over_the_rows_is_kept(cx: &mut TestAppContext) {
    #[cfg(target_os = "macos")]
    cx.update(super::super::browser_page::open_pages_in_browser_for_test);
    let shown = Shown::Text(Arc::new(edited_rows()));
    let (_folder, tab, cx) = tab_showing("README.md", shown, cx);
    tab.update_in(cx, |tab, window, cx| {
        tab.show_find_text("points", window, cx);
        tab.open_find(window, cx);
    });
    let is_find_focused = |cx: &mut VisualTestContext| {
        tab.update_in(cx, |tab, window, cx| {
            let field = tab.find_field.as_ref().unwrap();
            field.focus_handle(cx).is_focused(window)
        })
    };
    let is_tab_focused = |cx: &mut VisualTestContext| {
        tab.update_in(cx, |tab, window, cx| {
            tab.focus_handle.contains_focused(window, cx)
        })
    };
    assert!(is_find_focused(cx));

    choose(FileTabRendering::Rendered, cx);

    let refusal = Some(BarRefusal::ShowsRenderedPage);
    tab.update(cx, |tab, cx| {
        assert_eq!(tab.refusal_to_find(cx), refusal);
        assert!(!tab.takes_find(cx));
        assert!(tab.find_bar_report(cx).is_none());
    });
    assert!(is_tab_focused(cx) && !is_find_focused(cx));

    choose(FileTabRendering::Source, cx);
    let found = tab.read_with(cx, |tab, cx| tab.find_bar_report(cx));
    assert_eq!(found.unwrap().text, "points");
}
