use gpui::Entity;
use multishell_core::model::settings::{
    DiffAlgorithm, FileTabLayout, ShortcutOverrides, ShortcutPlatform,
};
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_daemon::FileReadOrder;
use multishell_ui::appearance::set_default_appearance_for_test;
use multishell_ui::components::scroll_bar::{Scrollable, drag_thumb_for_test};

use super::super::all_changes::tests::drag;
use super::super::diff::diff_rows::tests::patched_rows;
use super::super::diff_view::row_height;
use super::super::drag_selecting::DragSelecting;
use super::rows_view::SCROLL_BAR;
use super::*;

pub(super) fn three_rows() -> FileRows {
    patched_rows(&[" points = 1", " other", " points += 2"])
}

pub(super) fn unread_tab(cx: &mut Context<FileTab>) -> FileTab {
    FileTab::new(
        TabId::new(),
        WorktreeId::new("/repo"),
        "a.rs".to_owned(),
        None,
        cx,
    )
}

pub(in crate::files) fn shown_tab(
    cx: &mut gpui::TestAppContext,
) -> (Entity<FileTab>, &mut gpui::VisualTestContext) {
    cx.update(set_default_appearance_for_test);
    cx.update(|cx| {
        multishell_ui::key_binding::bind_keys_in(
            super::super::KEY_CONTEXT,
            super::super::shortcuts(&ShortcutOverrides::on(ShortcutPlatform::Mac)),
            cx,
        );
    });
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut view = unread_tab(cx);
        view.shown = Shown::Text(Arc::new(three_rows()));
        view
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.focus(&view.read(cx).focus_handle.clone(), cx));
    (view, cx)
}

pub(super) fn is_tab_focused(view: &Entity<FileTab>, cx: &mut gpui::VisualTestContext) -> bool {
    cx.update(|window, cx| view.read(cx).focus_handle.is_focused(window))
}

/// Over `row`'s line number, in the window.
pub(super) fn in_gutter(
    view: &Entity<FileTab>,
    row: usize,
    cx: &mut gpui::VisualTestContext,
) -> Point {
    let bounds = view.read_with(cx, |view, _| view.rows_scroll().bounds());
    let height = row_height(12.0);
    let top = super::super::diff_view::VERTICAL_INSET + height * row as f32 + height / 2.0;
    gpui::point(
        bounds.origin.x + gpui::px(height + 2.0),
        bounds.origin.y + gpui::px(top),
    )
}

pub(super) type Point = gpui::Point<Pixels>;

pub(in crate::files) fn clipboard_text(cx: &mut gpui::VisualTestContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}

pub(super) fn selected_text(
    view: &Entity<FileTab>,
    cx: &mut gpui::VisualTestContext,
) -> Option<String> {
    view.read_with(cx, |view, cx| view.selected_text(cx))
}

#[gpui::test]
fn a_drag_down_the_rows_then_copy_takes_the_lines_it_crossed(cx: &mut gpui::TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let (from, to) = (in_gutter(&view, 0, cx), in_gutter(&view, 2, cx));

    drag(from, to, cx);
    cx.simulate_keystrokes("cmd-c");

    assert_eq!(clipboard_text(cx).as_deref(), Some("points = 1\nother\n"));
}

#[gpui::test]
fn shift_and_the_arrows_grow_the_selection_from_a_click(cx: &mut gpui::TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let on_first = in_gutter(&view, 0, cx);
    cx.simulate_click(on_first, gpui::Modifiers::none());

    cx.simulate_keystrokes("shift-down shift-right shift-right cmd-c");
    assert_eq!(clipboard_text(cx).as_deref(), Some("points = 1\not"));
    cx.simulate_keystrokes("shift-end cmd-c");
    assert_eq!(
        clipboard_text(cx).as_deref(),
        Some("points = 1\nother\npoints += 2")
    );
}

#[test]
fn shift_grows_the_selection_by_a_word_to_a_lines_ends_and_by_a_paragraph() {
    for (keys, copied) in [
        ("alt-shift-right", "points"),
        (
            "alt-shift-right alt-shift-right alt-shift-right",
            "points = 1\nother",
        ),
        ("cmd-shift-right", "points = 1"),
        ("alt-shift-down alt-shift-down", "points = 1\nother"),
    ] {
        let mut cx = gpui::TestAppContext::single();
        let (view, cx) = shown_tab(&mut cx);
        let on_first = in_gutter(&view, 0, cx);
        cx.simulate_click(on_first, gpui::Modifiers::none());

        cx.simulate_keystrokes(keys);
        cx.simulate_keystrokes("cmd-c");

        assert_eq!(clipboard_text(cx).as_deref(), Some(copied), "{keys}");
    }
}

#[gpui::test]
fn the_keys_scroll_a_row_a_page_and_to_either_end_and_select_nothing(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = shown_tab(cx);
    let rows = patched_rows(&[" text"; 200]);
    view.update(cx, |view, cx| {
        view.shown = Shown::Text(Arc::new(rows));
        cx.notify();
    });
    cx.run_until_parked();
    let mut scrolled = |keys: &str| {
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
        view.read_with(cx, |view, _| {
            let handle = view.rows_scroll();
            (
                -f32::from(handle.offset().y),
                f32::from(handle.max_offset().y),
                f32::from(handle.bounds().size.height),
            )
        })
    };
    let row = row_height(12.0);

    assert_eq!(scrolled("down").0, row);
    let (paged, furthest, height) = scrolled("pagedown");
    assert!(paged > height - 2.0 * row && paged <= height + row);
    assert_eq!(scrolled("end").0, furthest);
    assert!(scrolled("pageup").0 < furthest);
    assert_eq!(scrolled("cmd-up").0, 0.0);
    assert!(view.read_with(cx, |view, _| view.selection.is_none()));
}

#[gpui::test]
fn a_right_click_opens_a_menu_whose_copy_takes_the_word_it_fell_on(cx: &mut gpui::TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let on_other = in_gutter(&view, 1, cx);
    let right = gpui::MouseButton::Right;

    cx.simulate_mouse_down(on_other, right, gpui::Modifiers::none());
    cx.simulate_mouse_up(on_other, right, gpui::Modifiers::none());
    assert_eq!(view.read_with(cx, |view, _| view.text_menu), Some(on_other));
    let copy = cx.debug_bounds("context-menu-item 2").unwrap().center();
    cx.simulate_click(copy, gpui::Modifiers::none());

    assert_eq!(clipboard_text(cx).as_deref(), Some("other"));
    assert_eq!(view.read_with(cx, |view, _| view.text_menu), None);
}

/// Two hundred lines, those at `added` each a change of its own.
pub(super) fn long_tab<'a>(
    added: &[usize],
    cx: &'a mut gpui::TestAppContext,
) -> (Entity<FileTab>, &'a mut gpui::VisualTestContext) {
    let (view, cx) = shown_tab(cx);
    let lines: Vec<&str> = (0..200)
        .map(|row| {
            if added.contains(&row) {
                "+new"
            } else {
                " kept"
            }
        })
        .collect();
    show_rows(&view, &lines, cx);
    (view, cx)
}

pub(in crate::files) fn show_rows(
    view: &Entity<FileTab>,
    lines: &[&str],
    cx: &mut gpui::VisualTestContext,
) {
    land_rows(view, lines, false, cx);
}

fn land_rows(
    view: &Entity<FileTab>,
    lines: &[&str],
    is_file_gone: bool,
    cx: &mut gpui::VisualTestContext,
) {
    view.update(cx, |view, cx| {
        view.land(Built::Text(patched_rows(lines)), is_file_gone, cx);
        cx.notify();
    });
    cx.run_until_parked();
}

pub(super) fn step(
    view: &Entity<FileTab>,
    direction: CycleDirection,
    cx: &mut gpui::VisualTestContext,
) -> Option<usize> {
    view.update(cx, |view, cx| view.step_change(direction, cx));
    cx.run_until_parked();
    boxed_row(view, cx)
}

pub(super) fn boxed_row(view: &Entity<FileTab>, cx: &mut gpui::VisualTestContext) -> Option<usize> {
    view.read_with(cx, |view, cx| view.stepped_rows(cx).map(|rows| rows.start))
}

#[gpui::test]
fn shift_and_down_with_nothing_selected_starts_at_the_first_row_in_view(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = long_tab(&[], cx);
    scroll_list(&view, -50.0 * row_height(12.0), cx);

    cx.simulate_keystrokes("shift-down");

    let rows = view.read_with(cx, |view, _| {
        let range = view.selection.as_ref().unwrap().range.clone();
        (range.start.row, range.end.row)
    });
    assert_eq!(rows, (50, 51));
}

/// A read that finds the file gone, `lines` being its committed text.
pub(super) fn show_deleted(
    view: &Entity<FileTab>,
    lines: &[&str],
    cx: &mut gpui::VisualTestContext,
) {
    land_rows(view, lines, true, cx);
}

/// As a read against the base branch leaves the tab.
pub(super) fn read_under_branch(view: &Entity<FileTab>, cx: &mut gpui::VisualTestContext) {
    view.update(cx, |view, cx| {
        view.read_key = Some(ReadKey {
            order: FileReadOrder {
                since: ChangesSince::BranchedFrom("main".to_owned()),
                algorithm: DiffAlgorithm::default(),
            },
            is_for_split: false,
        });
        cx.notify();
    });
    cx.run_until_parked();
}

pub(super) fn bind_the_find_field(cx: &mut gpui::VisualTestContext) {
    cx.update(|_, cx| {
        crate::key_bindings::bind_tab_fields_for_test(cx);
    });
}

#[gpui::test]
fn a_triple_click_then_copy_takes_the_line_and_its_break(cx: &mut gpui::TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let on_other = in_gutter(&view, 1, cx);

    cx.simulate_event(gpui::MouseDownEvent {
        button: gpui::MouseButton::Left,
        position: on_other,
        modifiers: gpui::Modifiers::none(),
        click_count: 3,
        first_mouse: false,
    });
    cx.simulate_mouse_up(on_other, gpui::MouseButton::Left, gpui::Modifiers::none());
    cx.simulate_keystrokes("cmd-c");

    assert_eq!(clipboard_text(cx).as_deref(), Some("other\n"));
}

#[gpui::test]
fn select_all_then_copy_takes_every_row(cx: &mut gpui::TestAppContext) {
    let (_view, cx) = shown_tab(cx);

    cx.simulate_keystrokes("cmd-a cmd-c");

    assert_eq!(
        clipboard_text(cx).as_deref(),
        Some("points = 1\nother\npoints += 2")
    );
}

#[gpui::test]
fn copy_with_nothing_selected_leaves_the_clipboard_alone(cx: &mut gpui::TestAppContext) {
    let (_view, cx) = shown_tab(cx);
    cx.write_to_clipboard(gpui::ClipboardItem::new_string("kept".to_owned()));

    cx.simulate_keystrokes("cmd-c");

    assert_eq!(clipboard_text(cx).as_deref(), Some("kept"));
}

#[gpui::test]
fn a_hidden_tab_lets_its_selection_go_with_its_rows(cx: &mut gpui::TestAppContext) {
    let (view, cx) = shown_tab(cx);
    view.update(cx, |view, cx| view.set_in_front(true, cx));
    cx.simulate_keystrokes("cmd-a");
    assert!(view.read_with(cx, |view, _| view.selection.is_some()));

    view.update(cx, |view, cx| view.set_in_front(false, cx));

    assert!(view.read_with(cx, |view, _| view.selection.is_none()));
}

pub(in crate::files) fn list_top(view: &Entity<FileTab>, cx: &mut gpui::VisualTestContext) -> f32 {
    view.read_with(cx, |view, _| f32::from(view.rows_scroll().offset().y))
}

pub(super) fn scroll_list(view: &Entity<FileTab>, y: f32, cx: &mut gpui::VisualTestContext) {
    view.read_with(cx, |view, _| {
        let handle = view.rows_scroll();
        handle.set_offset(gpui::point(gpui::px(0.0), gpui::px(y)));
    });
}

#[gpui::test]
fn dragging_the_scroll_bar_to_the_bottom_ends_at_the_last_row_and_selects_nothing(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = long_tab(&[2], cx);

    drag_thumb_for_test(SCROLL_BAR, 5000.0, cx);

    let furthest = view.read_with(cx, |view, cx| view.list.extent(cx).furthest);
    assert!(furthest > 100.0);
    assert_eq!(list_top(&view, cx), -furthest);
    assert!(view.read_with(cx, |view, _| view.selection.is_none()));
}

#[gpui::test]
fn a_tab_hidden_and_shown_again_lands_on_the_line_it_was_left_at(cx: &mut gpui::TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let row = row_height(12.0);
    view.update(cx, |view, cx| view.set_in_front(true, cx));
    scroll_list(&view, -row, cx);

    view.update(cx, |view, cx| view.set_in_front(false, cx));
    scroll_list(&view, 0.0, cx);
    view.update(cx, |view, cx| view.set_in_front(true, cx));
    view.update(cx, |view, cx| {
        view.land(Built::Text(three_rows()), false, cx)
    });

    assert_eq!(list_top(&view, cx), -row);
}

#[gpui::test]
fn a_saved_scroll_lands_when_the_rows_first_come(cx: &mut gpui::TestAppContext) {
    cx.update(set_default_appearance_for_test);
    let saved = FileTabScroll {
        line: 3,
        is_committed_line: false,
        rows_from_line: 0.0,
        x: 20.0,
    };
    let (view, cx) = cx.add_window_view(|_, cx| {
        FileTab::new(
            TabId::new(),
            WorktreeId::new("/repo"),
            "a.rs".to_owned(),
            Some(saved),
            cx,
        )
    });

    view.update(cx, |view, cx| {
        view.land(Built::Text(three_rows()), false, cx)
    });

    let row = row_height(12.0);
    assert_eq!(list_top(&view, cx), -2.0 * row);
    assert_eq!(view.read_with(cx, |view, _| view.offset_x), 20.0);
}

#[gpui::test]
fn the_quit_reads_each_open_tabs_scroll_by_its_line(cx: &mut gpui::TestAppContext) {
    let (view, cx) = shown_tab(cx);
    let row = row_height(12.0);
    scroll_list(&view, -row, cx);

    let scrolls = cx.update(|_, cx| file_tab_scrolls(cx));

    let id = view.read_with(cx, |view, _| view.id);
    assert_eq!(scrolls.get(&id).map(|scroll| scroll.line), Some(2));
}

/// A hundred lines, one replaced, then a hundred more: line n sits on
/// Unified's row n and on Split's row n - 1 past the change.
pub(super) fn edited_rows() -> FileRows {
    patched_rows(&[&[" same"; 100][..], &["-old", "+new"], &[" same"; 99]].concat())
}

#[gpui::test]
fn a_switch_to_split_keeps_the_line_at_the_top(cx: &mut gpui::TestAppContext) {
    let (_folder, store) = crate::workspace_state::empty_store_for_test();
    cx.update(|cx| crate::workspace_state::set_store_for_test(store, cx));
    cx.update(set_default_appearance_for_test);
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut view = unread_tab(cx);
        view.shown = Shown::Text(Arc::new(edited_rows()));
        view
    });
    cx.run_until_parked();
    let row = row_height(12.0);
    scroll_list(&view, -120.0 * row, cx);

    cx.update(|_, cx| {
        crate::workspace_state::change(cx, |store| {
            store.set_file_tab_layout(FileTabLayout::Split);
        });
    });
    cx.run_until_parked();

    assert_eq!(list_top(&view, cx), -119.0 * row);
}

pub(super) fn choose_layout(layout: FileTabLayout, cx: &mut gpui::VisualTestContext) {
    cx.update(|_, cx| {
        crate::workspace_state::change(cx, |store| store.set_file_tab_layout(layout));
    });
    cx.run_until_parked();
}

#[gpui::test]
fn a_sideways_scroll_past_the_widest_line_is_drawn_back_within_the_text(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = shown_tab(cx);

    view.update(cx, |view, cx| {
        view.set_width(1_000.0);
        view.offset_x = 5_000.0;
        cx.notify();
    });
    cx.run_until_parked();

    assert_eq!(view.read_with(cx, |view, _| view.offset_x), 0.0);
}
