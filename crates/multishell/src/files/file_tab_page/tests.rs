use std::collections::BTreeSet;
use std::path::Path;

use gpui::{Modifiers, TestAppContext, VisualTestContext, px, size};
use multishell_core::model::tabs::TabId;
use multishell_core::model::worktree::Worktree;
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_core::store::{StateFile, WorkspaceStore};
use multishell_daemon::{DiffLine, LineKind};
use tempfile::TempDir;

use super::super::change_steps::BarRefusal;
use super::super::notice::Notice;
use super::*;
use crate::appearance::ui_font_family;
use crate::metrics::{DEFAULT_UI_FONT_SIZE, Metrics};
use crate::theme::default_theme;
use crate::workspace_state::{change, saved_workspace, set_store_for_test};

const REPOSITORY: &str = "/repos/demo";

fn rows(lines: &[(LineKind, &str)]) -> FileRows {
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

fn edited_rows() -> FileRows {
    rows(&[
        (LineKind::Removed, "# Old"),
        (LineKind::Added, "# New"),
        (LineKind::Context, "points"),
    ])
}

fn tab_showing<'a>(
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

fn choose(rendering: FileTabRendering, cx: &mut VisualTestContext) {
    cx.update(|_, cx| change(cx, |store| store.set_file_tab_rendering(rendering)));
    cx.run_until_parked();
}

fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let bounds = cx.debug_bounds(selector).unwrap();
    cx.simulate_click(bounds.center(), Modifiers::none());
    cx.run_until_parked();
}

fn page_of(tab: &Entity<FileTab>, cx: &mut VisualTestContext) -> Option<Entity<RenderedPage>> {
    tab.read_with(cx, |tab, _| tab.page.as_ref().map(|page| page.view.clone()))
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
    assert_eq!(cx.debug_bounds("rendered-page"), None);

    click("segment Rendered", cx);
    assert_eq!(chosen(cx), FileTabRendering::Rendered);
    assert!(cx.debug_bounds("rendered-page").is_some());

    click("segment Source", cx);
    assert_eq!(chosen(cx), FileTabRendering::Source);
    assert_eq!(cx.debug_bounds("rendered-page"), None);
    assert!(page_of(&tab, cx).is_none());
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
fn a_page_has_no_rows_to_step_through_find_in_or_select(cx: &mut TestAppContext) {
    let shown = Shown::Text(Arc::new(edited_rows()));
    let (_folder, tab, cx) = tab_showing("README.md", shown, cx);
    tab.update_in(cx, |tab, window, cx| {
        tab.show_find_text("points", window, cx);
        tab.open_find(window, cx);
        tab.select_all(cx);
    });
    let is_focused = |cx: &mut VisualTestContext| {
        tab.update_in(cx, |tab, window, _| tab.focus_handle.is_focused(window))
    };
    assert!(!is_focused(cx));

    choose(FileTabRendering::Rendered, cx);

    let refusal = Some(BarRefusal::ShowsRenderedPage);
    tab.update(cx, |tab, cx| {
        tab.select_all(cx);
        assert_eq!(tab.refusal_to_step(CycleDirection::Next, cx), refusal);
        assert_eq!(tab.refusal_to_find(cx), refusal);
        assert_eq!(tab.step_ends(cx), (false, false));
        assert!(!tab.takes_find(cx));
        assert!(tab.find_bar_report(cx).is_none());
        assert!(tab.shown_selection(cx).is_none());
    });
    assert!(is_focused(cx));

    choose(FileTabRendering::Source, cx);
    let found = tab.read_with(cx, |tab, cx| tab.find_bar_report(cx));
    assert_eq!(found.unwrap().text, "points");
}

#[gpui::test]
fn rows_marked_afresh_over_the_same_text_keep_the_page_and_a_hidden_tab_drops_it(
    cx: &mut TestAppContext,
) {
    let shown = Shown::Text(Arc::new(edited_rows()));
    let (_folder, tab, cx) = tab_showing("README.md", shown, cx);
    choose(FileTabRendering::Rendered, cx);
    let page = page_of(&tab, cx).unwrap();
    let text = page.read_with(cx, |page, _| page.text());

    tab.update(cx, |tab, cx| {
        let committed = rows(&[(LineKind::Context, "# New"), (LineKind::Context, "points")]);
        tab.shown = Shown::Text(Arc::new(committed));
        cx.notify();
    });
    cx.run_until_parked();
    let same = page_of(&tab, cx).unwrap();
    assert_eq!(same, page);
    assert_eq!(same.read_with(cx, |page, _| page.text()), text);

    tab.update(cx, |tab, cx| {
        tab.set_in_front(true, cx);
        tab.set_in_front(false, cx);
    });
    assert!(page_of(&tab, cx).is_none());
}
