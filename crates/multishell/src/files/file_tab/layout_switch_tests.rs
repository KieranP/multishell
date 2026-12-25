//! What a switch between Unified and Split does to the text selected.

use gpui::{ClipboardItem, Entity, TestAppContext, VisualTestContext};
use multishell_core::model::settings::FileTabLayout;
use multishell_core::store::{StateFile, WorkspaceStore};
use tempfile::TempDir;

use super::super::diff::diff_rows::tests::patched_rows;
use super::tests::{choose_layout, clipboard_text, selected_text, show_rows, shown_tab};
use super::*;
use crate::workspace_state::set_store_for_test;

const EDITED: [&str; 3] = [" same", "-old", "+new"];

fn tab_of<'a>(
    lines: &[&str],
    cx: &'a mut TestAppContext,
) -> (Entity<FileTab>, TempDir, &'a mut VisualTestContext) {
    let folder = tempfile::tempdir().unwrap();
    let file = StateFile::new(folder.path().join("state.json"));
    let (store, _) = WorkspaceStore::restored_from(file);
    cx.update(|cx| set_store_for_test(store, cx));
    let (view, cx) = shown_tab(cx);
    show_rows(&view, lines, cx);
    (view, folder, cx)
}

#[gpui::test]
fn a_switch_of_layout_and_back_leaves_nothing_selected_or_to_copy(cx: &mut TestAppContext) {
    use FileTabLayout::{Split, Unified};
    let (view, _folder, cx) = tab_of(&EDITED, cx);
    for (made_in, other) in [(Unified, Split), (Split, Unified)] {
        choose_layout(made_in, cx);
        cx.simulate_keystrokes("cmd-a");
        assert!(selected_text(&view, cx).is_some(), "{made_in:?}");
        cx.write_to_clipboard(ClipboardItem::new_string("before".to_owned()));

        choose_layout(other, cx);
        choose_layout(made_in, cx);

        assert_eq!(selected_text(&view, cx), None, "{made_in:?}");
        cx.simulate_keystrokes("cmd-c");
        assert_eq!(clipboard_text(cx).as_deref(), Some("before"), "{made_in:?}");
    }
}

#[gpui::test]
fn a_hidden_tab_that_kept_its_rows_lets_its_selection_go_too(cx: &mut TestAppContext) {
    let (view, _folder, cx) = tab_of(&EDITED, cx);
    view.update(cx, |view, cx| view.set_in_front(true, cx));
    view.update(cx, |view, cx| {
        view.is_file_gone = true;
        view.select_all(cx);
        view.set_in_front(false, cx);
    });
    assert!(selected_text(&view, cx).is_some());

    choose_layout(FileTabLayout::Split, cx);
    choose_layout(FileTabLayout::Unified, cx);

    assert_eq!(selected_text(&view, cx), None);
}

#[gpui::test]
fn a_switch_that_leaves_a_file_with_no_split_in_unified_keeps_its_selection(
    cx: &mut TestAppContext,
) {
    let (view, _folder, cx) = tab_of(&[" same", "+new"], cx);
    cx.simulate_keystrokes("cmd-a");
    let selected = selected_text(&view, cx);
    assert!(selected.is_some());

    choose_layout(FileTabLayout::Split, cx);

    assert_eq!(selected_text(&view, cx), selected);
}

#[gpui::test]
fn a_re_read_that_ends_split_lets_go_of_what_was_selected_in_it(cx: &mut TestAppContext) {
    let (view, _folder, cx) = tab_of(&EDITED, cx);
    choose_layout(FileTabLayout::Split, cx);
    cx.simulate_keystrokes("cmd-a");
    assert!(selected_text(&view, cx).is_some());

    view.update(cx, |view, cx| {
        let mut rows = patched_rows(&EDITED);
        rows.has_mode_change = true;
        view.land(Built::Text(rows), false, cx);
        assert!(view.selection.is_none());
    });
}
