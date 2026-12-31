use multishell_git::ChangeKind;
use multishell_ui::appearance::set_default_appearance_for_test;
use multishell_ui::components::scroll_bar::drag_thumb_for_test;
use multishell_ui::nodes_for_test::SpokenNodes;
use multishell_ui::theme::InterfaceSection;

use super::super::bar_menu::{MENU_BUTTON_SIDE, menu_right_inset};
use super::super::bar_parts::BAR_HEIGHT;
use super::super::diff::diff_rows::tests::patched_rows;
use super::super::diff_view::row_height;
use super::super::file_tab::tests::clipboard_text;
use super::super::review::test_support::{WORKTREE, list_the_worktree};
use super::super::wheel_axis::tests::swipe;
use super::file_header::HEADER_HEIGHT;
use super::item_geometry::{at_top, rows_across};
use super::view::SCROLL_BAR;
use super::*;
use crate::files_panel::ListedChange;
use crate::find::{FindBarReport, HasFindBar};
use crate::test_support::drawn_elements::click;
use crate::themes::test_support::assert_focused_field_takes_a_chosen_theme;
use crate::workspace_state::change;

pub(super) fn path(index: usize) -> String {
    format!("f{index:03}.rs")
}

pub(super) fn land_rows(
    file: usize,
    content: Content,
    view: &gpui::Entity<AllChangesTab>,
    cx: &mut gpui::VisualTestContext,
) {
    view.update(cx, |view, cx| {
        view.land_file(&path(file), content, false, cx);
    });
    cx.run_until_parked();
}

pub(in crate::files) fn modified_file(
    path: &str,
    lines: Option<LineCounts>,
    content: Content,
) -> ChangedFile {
    ChangedFile {
        change: ListedChange {
            path: path.to_owned(),
            kind: ChangeKind::Modified,
            lines,
        },
        content,
        is_file_gone: false,
    }
}

fn unread_files(count: usize) -> Vec<ChangedFile> {
    (0..count)
        .map(|index| modified_file(&path(index), Some(LineCounts::new(1, 1)), Content::Unread))
        .collect()
}

pub(super) fn patched(lines: &[impl AsRef<str>]) -> Content {
    Content::Rows(Arc::new(patched_rows(lines)))
}

fn tab_not_yet_listed<'a>(
    files: Vec<ChangedFile>,
    worktree: &str,
    cx: &'a mut gpui::TestAppContext,
) -> (gpui::Entity<AllChangesTab>, &'a mut gpui::VisualTestContext) {
    cx.update(set_default_appearance_for_test);
    let (view, cx) = cx.add_window_view(|_, cx| AllChangesTab::new(WorktreeId::new(worktree), cx));
    view.update(cx, |view, cx| {
        view.files = files;
        view.rebuild(cx);
    });
    cx.run_until_parked();
    (view, cx)
}

pub(in crate::files) fn tab_listing<'a>(
    files: Vec<ChangedFile>,
    worktree: &str,
    cx: &'a mut gpui::TestAppContext,
) -> (gpui::Entity<AllChangesTab>, &'a mut gpui::VisualTestContext) {
    let (view, cx) = tab_not_yet_listed(files, worktree, cx);
    view.update(cx, |view, cx| {
        view.has_listed = true;
        cx.notify();
    });
    cx.run_until_parked();
    (view, cx)
}

fn wide_files(count: usize) -> Vec<ChangedFile> {
    let line = format!("+{}", "x".repeat(400));
    let rows = Arc::new(patched_rows(&vec![line.as_str(); 60]));
    unread_files(count)
        .into_iter()
        .map(|file| ChangedFile {
            content: Content::Rows(rows.clone()),
            ..file
        })
        .collect()
}

pub(super) fn swipe_rows(moves: &[(f32, f32)], cx: &mut gpui::VisualTestContext) {
    swipe(gpui::point(px(300.0), px(150.0)), moves, cx);
}

pub(super) fn wide_tab(
    cx: &mut gpui::TestAppContext,
) -> (gpui::Entity<AllChangesTab>, &mut gpui::VisualTestContext) {
    tab_not_yet_listed(wide_files(2), "/repo", cx)
}

#[gpui::test]
fn only_the_files_the_list_lays_out_are_near_enough_to_read(cx: &mut gpui::TestAppContext) {
    let (view, cx) = tab_not_yet_listed(unread_files(200), "/repo", cx);

    let near = view.read_with(cx, |view, _| view.near.clone());
    assert!(near.contains(&path(0)));
    assert!(!near.contains(&path(199)));

    view.update(cx, |view, cx| {
        view.list.scroll_to(at_top(view.items.len() - 1));
        cx.notify();
    });
    cx.run_until_parked();

    let near = view.read_with(cx, |view, _| view.near.clone());
    assert!(near.contains(&path(199)));
    assert!(!near.contains(&path(0)));
}

pub(super) fn held_after_scrolling_to(
    item_ix: usize,
    view: &gpui::Entity<AllChangesTab>,
    cx: &mut gpui::VisualTestContext,
) -> Option<StickyHeader> {
    view.update(cx, |view, cx| {
        view.list.scroll_to(at_top(item_ix));
        cx.notify();
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| view.sticky_header())
}

#[gpui::test]
fn a_files_header_is_held_over_its_rows_until_the_next_header_pushes_it_up(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = tab_not_yet_listed(unread_files(30), "/repo", cx);

    assert_eq!(held_after_scrolling_to(0, &view, cx), None);
    assert_eq!(held_after_scrolling_to(1, &view, cx), None);

    let over_notice = held_after_scrolling_to(2, &view, cx);
    assert_eq!(over_notice.map(|held| held.file), Some(0));
    assert!(over_notice.is_some_and(|held| held.takes_clicks()));

    let over_bottom = held_after_scrolling_to(3, &view, cx);
    assert_eq!(over_bottom.map(|held| held.file), Some(0));
    assert!(over_bottom.is_some_and(|held| !held.takes_clicks()));
}

#[gpui::test]
fn a_pushed_up_header_stays_pushed_up_when_the_list_is_built_again(cx: &mut gpui::TestAppContext) {
    use super::view::STICKY_HEADER_SELECTOR;

    let (view, cx) = tab_not_yet_listed(unread_files(30), "/repo", cx);
    held_after_scrolling_to(3, &view, cx);
    let pushed_top = cx
        .debug_bounds(STICKY_HEADER_SELECTOR)
        .map(|bounds| bounds.top());

    view.update(cx, |view, cx| view.rebuild(cx));
    cx.run_until_parked();

    assert!(pushed_top.is_some());
    assert_eq!(
        cx.debug_bounds(STICKY_HEADER_SELECTOR)
            .map(|bounds| bounds.top()),
        pushed_top
    );
}

pub(super) fn added_rows(texts: &[impl AsRef<str>]) -> Content {
    let lines: Vec<String> = texts
        .iter()
        .map(|text| format!("+{}", text.as_ref()))
        .collect();
    patched(&lines)
}

fn finding_tab<'a>(
    files: &[&[&str]],
    cx: &'a mut gpui::TestAppContext,
) -> (gpui::Entity<AllChangesTab>, &'a mut gpui::VisualTestContext) {
    tab_of(files.iter().map(|texts| added_rows(texts)).collect(), cx)
}

fn bind_tab_keys(cx: &mut gpui::TestAppContext) {
    use multishell_core::model::settings::{ShortcutOverrides, ShortcutPlatform};

    cx.update(|cx| {
        let defaults = ShortcutOverrides::on(ShortcutPlatform::Mac);
        let shortcuts = super::super::shortcuts(&defaults);
        multishell_ui::key_binding::bind_keys_in(super::super::KEY_CONTEXT, shortcuts, cx);
        crate::key_bindings::bind_tab_fields_for_test(cx);
    });
}

pub(super) fn tab_of(
    contents: Vec<Content>,
    cx: &mut gpui::TestAppContext,
) -> (gpui::Entity<AllChangesTab>, &mut gpui::VisualTestContext) {
    bind_tab_keys(cx);
    let files = unread_files(contents.len()).into_iter().zip(contents);
    let files = files.map(|(file, content)| ChangedFile { content, ..file });
    let (view, cx) = tab_not_yet_listed(files.collect(), "/repo", cx);
    cx.update(|window, cx| window.focus(&view.read(cx).focus_handle.clone(), cx));
    (view, cx)
}

#[gpui::test]
fn a_worktrees_name_keeps_to_one_line_of_the_empty_page_where_it_fits(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = tab_of(Vec::new(), cx);
    let _folder = list_the_worktree(cx);
    cx.update(|_, cx| {
        change(cx, |store| {
            store.set_custom_name(&WorktreeId::new(WORKTREE), Some("fix/login-v2"));
        });
    });
    let mut title_at = |width| {
        view.update(cx, |view, cx| {
            view.has_listed = true;
            view.set_width(width);
            cx.notify();
        });
        cx.run_until_parked();
        let spoken = SpokenNodes::of(cx);
        let read = spoken.values("Label");
        let title = read.iter().find(|it| it.starts_with("No uncommitted"));
        (*title.unwrap()).to_owned()
    };

    assert_eq!(
        title_at(900.0),
        "No uncommitted changes in fix/\u{2060}login-\u{2060}v2"
    );
    assert_eq!(title_at(60.0), "No uncommitted changes in fix/login-v2");
}

fn selected_place(
    view: &gpui::Entity<AllChangesTab>,
    cx: &mut gpui::VisualTestContext,
) -> Option<(String, usize)> {
    view.read_with(cx, |view, _| {
        view.found_place().map(|place| (place.path, place.row))
    })
}

#[gpui::test]
fn find_counts_the_matches_across_files_and_steps_from_one_file_to_the_next(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = finding_tab(&[&["a marker", "none"], &["no", "marker", "Marker"]], cx);

    cx.simulate_keystrokes("cmd-f");
    cx.simulate_input("marker");
    cx.run_until_parked();

    assert_eq!(find_count(&view, cx).as_deref(), Some("1/3"));
    assert_eq!(selected_place(&view, cx), Some((path(0), 0)));

    cx.simulate_keystrokes("cmd-g");
    assert_eq!(selected_place(&view, cx), Some((path(1), 1)));
    cx.simulate_keystrokes("cmd-shift-g cmd-shift-g");
    assert_eq!(selected_place(&view, cx), Some((path(1), 2)));
}

#[gpui::test]
fn a_step_to_a_match_off_screen_scrolls_the_list_to_it(cx: &mut gpui::TestAppContext) {
    let filler: Vec<&str> = vec!["filler"; 80];
    let mut far = filler.clone();
    far.push("marker");
    let (view, cx) = finding_tab(&[&["marker"], &far, &filler], cx);
    cx.simulate_keystrokes("cmd-f");
    cx.simulate_input("marker");
    cx.run_until_parked();

    cx.simulate_keystrokes("cmd-g");
    cx.run_until_parked();

    view.read_with(cx, |view, _| {
        let item = view.find.selected_match().unwrap().at;
        let found = view.list.bounds_for_item(item.0).unwrap();
        let shown = view.list.viewport_bounds();
        assert!(found.top() > shown.top() && found.bottom() < shown.bottom());
    });
}

#[gpui::test]
fn a_collapsed_files_lines_are_not_searched(cx: &mut gpui::TestAppContext) {
    let (view, cx) = finding_tab(&[&["marker"], &["marker", "marker"]], cx);
    cx.simulate_keystrokes("cmd-f");
    cx.simulate_input("marker");
    cx.run_until_parked();

    view.update(cx, |view, cx| view.toggle_collapsed(1, cx));

    assert_eq!(find_count(&view, cx).as_deref(), Some("1/1"));
}

#[gpui::test]
fn the_selected_match_stays_on_its_line_when_a_file_above_it_gains_rows(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = finding_tab(&[&["marker"], &["a marker"]], cx);
    cx.simulate_keystrokes("cmd-f");
    cx.simulate_input("marker");
    cx.simulate_keystrokes("cmd-g");
    cx.run_until_parked();

    view.update(cx, |view, cx| {
        view.land_file(
            &path(0),
            added_rows(&["marker", "marker", "marker"]),
            false,
            cx,
        );
    });

    assert_eq!(selected_place(&view, cx), Some((path(1), 0)));
    assert_eq!(find_count(&view, cx).as_deref(), Some("4/4"));
}

#[gpui::test]
fn the_selected_match_stays_on_its_line_when_one_like_it_is_added_above_in_its_file(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = finding_tab(&[&["none"], &["xxxx", "a"]], cx);
    cx.simulate_keystrokes("cmd-f");
    cx.simulate_input("a");
    cx.run_until_parked();
    assert_eq!(selected_place(&view, cx), Some((path(1), 1)));

    land_rows(1, added_rows(&["a", "xxxx", "a"]), &view, cx);

    assert_eq!(selected_place(&view, cx), Some((path(1), 2)));
}

#[gpui::test]
fn the_selected_match_stays_in_its_file_while_one_is_left_there(cx: &mut gpui::TestAppContext) {
    let (view, cx) = finding_tab(&[&["a", "xxxx", "xxxx", "a"], &["a"]], cx);
    cx.simulate_keystrokes("cmd-f");
    cx.simulate_input("a");
    cx.simulate_keystrokes("cmd-g");
    cx.run_until_parked();
    assert_eq!(selected_place(&view, cx), Some((path(0), 3)));

    land_rows(0, added_rows(&["a", "xxxx"]), &view, cx);
    assert_eq!(selected_place(&view, cx), Some((path(0), 0)));

    land_rows(0, added_rows(&["xxxx"]), &view, cx);
    assert_eq!(selected_place(&view, cx), Some((path(1), 0)));
}

const FOUND_IN_TWO_FILES: [&[&str]; 2] = [&["marker", "marker"], &["marker", "none", "marker"]];

fn at_the_last_of_four_matches(
    cx: &mut gpui::TestAppContext,
) -> (gpui::Entity<AllChangesTab>, &mut gpui::VisualTestContext) {
    let (view, cx) = finding_tab(&FOUND_IN_TWO_FILES, cx);
    cx.simulate_keystrokes("cmd-f");
    cx.simulate_input("marker");
    cx.simulate_keystrokes("cmd-shift-g");
    cx.run_until_parked();
    assert_eq!(selected_place(&view, cx), Some((path(1), 2)));
    (view, cx)
}

fn hide_and_show(view: &gpui::Entity<AllChangesTab>, cx: &mut gpui::VisualTestContext) {
    view.update(cx, |view, cx| {
        view.is_in_front = true;
        view.set_in_front(false, cx);
        view.set_in_front(true, cx);
    });
    cx.run_until_parked();
}

fn land_found_file(
    file: usize,
    view: &gpui::Entity<AllChangesTab>,
    cx: &mut gpui::VisualTestContext,
) {
    land_rows(file, added_rows(FOUND_IN_TWO_FILES[file]), view, cx);
}

fn find_count(
    view: &gpui::Entity<AllChangesTab>,
    cx: &mut gpui::VisualTestContext,
) -> Option<String> {
    view.read_with(cx, |view, _| view.find.shown_count().map(|it| it.label()))
}

#[gpui::test]
fn the_chosen_match_comes_back_with_its_rows_after_a_hide_or_another_scope(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = at_the_last_of_four_matches(cx);

    hide_and_show(&view, cx);
    land_found_file(0, &view, cx);
    hide_and_show(&view, cx);
    land_found_file(0, &view, cx);
    land_found_file(1, &view, cx);
    assert_eq!(selected_place(&view, cx), Some((path(1), 2)));
    assert_eq!(find_count(&view, cx).as_deref(), Some("4/4"));

    land_by(&[path(0), path(1)], since_branch("main"), &view, cx);
    land_found_file(0, &view, cx);
    land_found_file(1, &view, cx);
    assert_eq!(selected_place(&view, cx), Some((path(1), 2)));
}

#[gpui::test]
fn the_chosen_match_is_on_its_line_in_a_layout_chosen_while_its_rows_were_away(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = tab_of(vec![replaced_lines(5)], cx);
    cx.simulate_keystrokes("cmd-f");
    cx.simulate_input("new");
    cx.simulate_keystrokes("cmd-g cmd-g");
    cx.run_until_parked();
    assert_eq!(selected_place(&view, cx), Some((path(0), 7)));

    for (is_split, row) in [(true, 2), (false, 7)] {
        hide_and_show(&view, cx);
        switch_layout(is_split, &view, cx);
        land_rows(0, replaced_lines(5), &view, cx);

        assert_eq!(selected_place(&view, cx), Some((path(0), row)));
    }
}

#[gpui::test]
fn a_find_step_before_the_chosen_matchs_rows_are_back_is_not_undone_by_them(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = at_the_last_of_four_matches(cx);
    hide_and_show(&view, cx);
    land_found_file(0, &view, cx);

    cx.simulate_keystrokes("cmd-g");
    let stepped_to = selected_place(&view, cx);
    land_found_file(1, &view, cx);

    assert_eq!(stepped_to, Some((path(0), 0)));
    assert_eq!(selected_place(&view, cx), stepped_to);
}

#[gpui::test]
fn a_find_begun_again_while_the_rows_are_away_starts_from_the_first_match(
    cx: &mut gpui::TestAppContext,
) {
    for begin_again in ["escape cmd-f", "cmd-a m a r k e r"] {
        let (view, cx) = at_the_last_of_four_matches(cx);
        hide_and_show(&view, cx);

        cx.simulate_keystrokes(begin_again);
        land_found_file(0, &view, cx);
        land_found_file(1, &view, cx);

        assert_eq!(
            selected_place(&view, cx),
            Some((path(0), 0)),
            "{begin_again}"
        );
    }
}

#[gpui::test]
fn the_chosen_match_outlasts_a_list_that_failed_and_goes_with_its_file(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = at_the_last_of_four_matches(cx);
    let both = [path(0), path(1)];
    hide_and_show(&view, cx);
    view.update(cx, |view, cx| {
        let order = listing_order(multishell_git::ChangesSince::Head);
        let error = multishell_daemon::ClientError::Disconnected;
        view.note_list_failed(&error, order, reading_order(), cx);
    });
    land(&both, &view, cx);
    land_found_file(0, &view, cx);
    land_found_file(1, &view, cx);
    assert_eq!(selected_place(&view, cx), Some((path(1), 2)));

    hide_and_show(&view, cx);
    land(&both[..1], &view, cx);
    land(&both, &view, cx);
    land_found_file(0, &view, cx);
    land_found_file(1, &view, cx);
    assert_eq!(selected_place(&view, cx).map(|it| it.0), Some(path(0)));
}

#[gpui::test]
fn the_chosen_match_outlasts_another_scope_whose_list_failed(cx: &mut gpui::TestAppContext) {
    let (view, cx) = at_the_last_of_four_matches(cx);
    view.update(cx, |view, cx| {
        let read_with = FileReadOrder {
            since: since_branch("main"),
            ..reading_order()
        };
        let error = multishell_daemon::ClientError::Disconnected;
        view.note_list_failed(&error, listing_order(since_branch("main")), read_with, cx);
    });

    land(&[path(0), path(1)], &view, cx);
    land_found_file(0, &view, cx);
    land_found_file(1, &view, cx);

    assert_eq!(selected_place(&view, cx), Some((path(1), 2)));
}

#[gpui::test]
fn an_open_find_field_takes_a_theme_chosen_over_it(cx: &mut gpui::TestAppContext) {
    let (view, cx) = finding_tab(&[&["marker"]], cx);
    view.update_in(cx, |view, window, cx| {
        view.show_find_text("absent", window, cx);
        view.open_find_on_selection(window, cx);
    });

    assert_focused_field_takes_a_chosen_theme(InterfaceSection::FindBar, cx);
}

#[gpui::test]
fn closing_find_clears_its_matches(cx: &mut gpui::TestAppContext) {
    let (view, cx) = finding_tab(&[&["marker"]], cx);
    cx.simulate_keystrokes("cmd-f");
    cx.simulate_input("marker");
    cx.run_until_parked();

    cx.simulate_keystrokes("escape");
    cx.run_until_parked();

    view.read_with(cx, |view, _| {
        assert!(view.find_field.is_none());
        assert!(view.find.matches.is_empty());
        assert!(view.drawn_matches(0).is_none());
    });
}

#[gpui::test]
fn a_closed_finds_text_finds_nothing_until_cmd_f_brings_it_back_selected(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = finding_tab(&[&["marker"], &["marker"]], cx);
    let count =
        |cx: &mut gpui::VisualTestContext| view.read_with(cx, |view, _| view.find.matches.len());
    cx.simulate_keystrokes("cmd-f");
    cx.simulate_input("marker");
    cx.simulate_keystrokes("cmd-g escape");
    view.update(cx, |view, cx| {
        view.land_file(&path(0), added_rows(&["marker", "marker"]), false, cx);
        view.selection = None;
    });
    assert_eq!(count(cx), 0);

    cx.simulate_keystrokes("cmd-f");
    assert_eq!(count(cx), 3);
    assert_eq!(selected_place(&view, cx), Some((path(0), 0)));
    cx.simulate_input("other");
    assert_eq!(
        view.read_with(cx, |view, _| view.find.text.clone()),
        "other"
    );
}

#[gpui::test]
fn a_helpers_find_is_counted_only_once_the_tab_in_front_has_listed(cx: &mut gpui::TestAppContext) {
    let (view, cx) = finding_tab(&[&["a marker"], &["marker"]], cx);
    let report =
        |cx: &mut gpui::VisualTestContext| view.read_with(cx, |view, _| view.find_bar_report());
    let refusal =
        |cx: &mut gpui::VisualTestContext| view.read_with(cx, |view, _| view.refusal_to_find());

    assert_eq!(refusal(cx), Some(BarRefusal::NotRead));
    view.update_in(cx, |view, window, cx| {
        view.show_find_text("marker", window, cx);
    });
    cx.run_until_parked();
    let uncounted = FindBarReport {
        text: "marker".to_owned(),
        total: None,
        selected: None,
    };
    assert_eq!(report(cx), Some(uncounted.clone()));

    view.update(cx, |view, _| {
        view.is_in_front = true;
        view.has_listed = true;
    });
    let counted = FindBarReport {
        total: Some(2),
        selected: Some(0),
        ..uncounted
    };
    assert_eq!(report(cx), Some(counted));
    assert_eq!(refusal(cx), None);
    let is_tab_focused = cx.update(|window, cx| view.read(cx).focus_handle.is_focused(window));
    assert!(is_tab_focused);
}

pub(super) type WindowPoint = gpui::Point<gpui::Pixels>;

/// On the line number of `file`'s `row`, right of the +, in the window.
pub(super) fn in_gutter(
    view: &gpui::Entity<AllChangesTab>,
    file: usize,
    row: usize,
    cx: &mut gpui::VisualTestContext,
) -> WindowPoint {
    view.read_with(cx, |view, _| {
        let item = view
            .items
            .iter()
            .position(|item| *item == Item::Row { file, row })
            .unwrap_or_default();
        let bounds = view.list.bounds_for_item(item).unwrap_or_default();
        let (left, _) = rows_across(view.list.viewport_bounds());
        gpui::point(px(left + row_height(12.0) + 2.0), bounds.center().y)
    })
}

pub(in crate::files) fn drag(from: WindowPoint, to: WindowPoint, cx: &mut gpui::VisualTestContext) {
    cx.simulate_mouse_down(from, gpui::MouseButton::Left, gpui::Modifiers::none());
    cx.simulate_mouse_move(to, gpui::MouseButton::Left, gpui::Modifiers::none());
    cx.simulate_mouse_up(to, gpui::MouseButton::Left, gpui::Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
fn a_drag_down_a_files_rows_then_copy_takes_the_lines_it_crossed(cx: &mut gpui::TestAppContext) {
    let (view, cx) = finding_tab(&[&["alpha", "beta", "gamma"]], cx);
    let (from, to) = (in_gutter(&view, 0, 0, cx), in_gutter(&view, 0, 2, cx));

    drag(from, to, cx);
    cx.simulate_keystrokes("cmd-c");

    assert_eq!(clipboard_text(cx).as_deref(), Some("alpha\nbeta\n"));
}

#[gpui::test]
fn a_drag_into_the_next_file_stops_at_the_end_of_the_file_it_began_in(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = finding_tab(&[&["alpha", "beta"], &["other"]], cx);
    let (from, to) = (in_gutter(&view, 0, 0, cx), in_gutter(&view, 1, 0, cx));

    drag(from, to, cx);
    cx.simulate_keystrokes("cmd-c");

    assert_eq!(clipboard_text(cx).as_deref(), Some("alpha\nbeta"));
}

#[gpui::test]
fn select_all_then_copy_takes_the_whole_of_the_file_at_the_top(cx: &mut gpui::TestAppContext) {
    let (_view, cx) = finding_tab(&[&["alpha", "beta"], &["other"]], cx);

    cx.simulate_keystrokes("cmd-a cmd-c");

    assert_eq!(clipboard_text(cx).as_deref(), Some("alpha\nbeta"));
}

#[gpui::test]
fn select_all_takes_the_file_a_click_chose(cx: &mut gpui::TestAppContext) {
    let (view, cx) = finding_tab(&[&["alpha", "beta"], &["other", "more"]], cx);
    let on_other = in_gutter(&view, 1, 0, cx);

    drag(on_other, on_other, cx);
    cx.simulate_keystrokes("cmd-a cmd-c");

    assert_eq!(clipboard_text(cx).as_deref(), Some("other\nmore"));
}

#[gpui::test]
fn the_match_find_chose_is_what_copy_takes(cx: &mut gpui::TestAppContext) {
    let (_view, cx) = finding_tab(&[&["alpha"], &["a beta"]], cx);
    cx.simulate_keystrokes("cmd-f");
    cx.simulate_input("eta");
    cx.run_until_parked();

    cx.simulate_keystrokes("escape cmd-c");

    assert_eq!(clipboard_text(cx).as_deref(), Some("eta"));
}

#[gpui::test]
fn shift_and_the_keys_grow_a_selection_to_its_own_files_end_and_no_further(
    cx: &mut gpui::TestAppContext,
) {
    let (_view, cx) = finding_tab(&[&["alpha", "beta"], &["other"]], cx);

    cx.simulate_keystrokes("shift-down cmd-c");
    assert_eq!(clipboard_text(cx).as_deref(), Some("alpha\n"));
    cx.simulate_keystrokes("shift-end cmd-c");
    assert_eq!(clipboard_text(cx).as_deref(), Some("alpha\nbeta"));
}

#[gpui::test]
fn shift_grows_a_selection_by_a_word_and_a_paragraph_and_no_further_than_its_file(
    cx: &mut gpui::TestAppContext,
) {
    let (_view, cx) = finding_tab(&[&["alpha one", "beta"], &["other"]], cx);

    cx.simulate_keystrokes("alt-shift-right cmd-c");
    assert_eq!(clipboard_text(cx).as_deref(), Some("alpha"));
    cx.simulate_keystrokes("cmd-shift-right cmd-c");
    assert_eq!(clipboard_text(cx).as_deref(), Some("alpha one"));
    cx.simulate_keystrokes("alt-shift-down alt-shift-down cmd-c");
    assert_eq!(clipboard_text(cx).as_deref(), Some("alpha one\nbeta"));
}

#[gpui::test]
fn dragging_the_scroll_bar_reaches_the_end_and_unlights_a_clicked_file(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = wide_tab(cx);
    cx.simulate_resize(gpui::size(px(800.0), px(420.0)));
    cx.run_until_parked();
    view.update(cx, |view, _| view.lit_by_click = Some(path(0)));

    drag_thumb_for_test(SCROLL_BAR, 5000.0, cx);

    view.read_with(cx, |view, _| {
        let last = view.items.len() - 1;
        let bottom = view.list.bounds_for_item(last).map(|it| it.bottom());
        assert_eq!(bottom, Some(view.list.viewport_bounds().bottom()));
        assert_eq!(view.lit_by_click, None);
    });
}

#[gpui::test]
fn the_keys_scroll_the_list_by_a_page_and_to_either_end_and_back(cx: &mut gpui::TestAppContext) {
    let (view, cx) = wide_tab(cx);
    bind_tab_keys(cx);
    cx.update(|window, cx| window.focus(&view.read(cx).focus_handle.clone(), cx));
    cx.simulate_resize(gpui::size(px(800.0), px(420.0)));
    cx.run_until_parked();
    let mut top = |keys: &str| {
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
        view.read_with(cx, |view, _| view.list.logical_scroll_top().item_ix)
    };

    let after_a_page = top("pagedown");
    assert!(after_a_page > 10);
    let after_two = top("pagedown");
    assert!(top("pageup").abs_diff(after_a_page) <= 1);
    let at_the_end = top("end");
    assert!(at_the_end > after_two);
    let page = after_two - after_a_page;
    assert!((at_the_end - top("pageup")).abs_diff(page) <= 2);
    assert_eq!(top("home"), 0);
}

#[gpui::test]
fn the_keys_reckon_by_the_rows_in_sight_below_the_held_header(cx: &mut gpui::TestAppContext) {
    let (view, cx) = wide_tab(cx);
    bind_tab_keys(cx);
    cx.update(|window, cx| window.focus(&view.read(cx).focus_handle.clone(), cx));
    cx.simulate_resize(gpui::size(px(800.0), px(420.0)));
    held_after_scrolling_to(10, &view, cx);
    let in_sight = |cx: &mut gpui::VisualTestContext| -> Vec<usize> {
        view.read_with(cx, |view, _| {
            let list = view.list.viewport_bounds();
            (0..view.items.len())
                .filter(|item| {
                    view.list.bounds_for_item(*item).is_some_and(|it| {
                        it.top() >= list.top() + px(HEADER_HEIGHT) && it.bottom() <= list.bottom()
                    })
                })
                .collect()
        })
    };
    let before = in_sight(cx);

    cx.simulate_keystrokes("pagedown");
    cx.run_until_parked();
    let after = in_sight(cx);
    let last = before.last().unwrap();
    assert!(
        (last - 1..=last + 1).contains(&after[0]),
        "{before:?} {after:?}"
    );

    cx.simulate_keystrokes("shift-down");
    cx.run_until_parked();
    let first = view.read_with(cx, |view, _| {
        let (file, selection) = view.shown_selection().unwrap();
        let row = selection.range.start.row;
        let is_first = |item: &Item| *item == Item::Row { file, row };
        view.items.iter().position(is_first)
    });
    assert_eq!(first, Some(after[0]));
}

#[gpui::test]
fn a_right_click_opens_a_menu_on_the_word_it_fell_on(cx: &mut gpui::TestAppContext) {
    let (view, cx) = finding_tab(&[&["alpha beta"]], cx);
    let on_row = in_gutter(&view, 0, 0, cx);
    let right = gpui::MouseButton::Right;

    cx.simulate_mouse_down(on_row, right, gpui::Modifiers::none());
    cx.simulate_mouse_up(on_row, right, gpui::Modifiers::none());

    assert!(view.read_with(cx, |view, _| view.text_menu.is_some()));
    cx.simulate_keystrokes("c o p enter");
    assert_eq!(clipboard_text(cx).as_deref(), Some("alpha"));
}

#[gpui::test]
fn find_takes_the_selected_text_and_shift_return_steps_back_across_files(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = finding_tab(&[&["alpha"], &["alpha"]], cx);
    cx.simulate_keystrokes("shift-end cmd-f");
    assert_eq!(selected_place(&view, cx), Some((path(0), 0)));
    assert!(view.read_with(cx, |view, _| view.find.text == "alpha"));

    cx.simulate_keystrokes("shift-enter");

    assert_eq!(selected_place(&view, cx), Some((path(1), 0)));
}

#[gpui::test]
fn find_asked_again_from_the_tab_selects_the_bars_text(cx: &mut gpui::TestAppContext) {
    let (view, cx) = finding_tab(&[&["alpha"]], cx);
    cx.simulate_keystrokes("cmd-f");
    cx.simulate_input("oth");
    cx.simulate_keystrokes("cmd-f");
    cx.simulate_input("er");
    assert_eq!(
        view.read_with(cx, |view, _| view.find.text.clone()),
        "other"
    );

    view.update_in(cx, |view, window, cx| window.focus(&view.focus_handle, cx));
    cx.simulate_keystrokes("cmd-f");
    cx.simulate_input("poi");

    assert_eq!(view.read_with(cx, |view, _| view.find.text.clone()), "poi");
}

#[gpui::test]
fn find_takes_the_selected_text_with_the_keyboard_elsewhere_and_its_close_gives_it_the_tab(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = finding_tab(&[&["alpha"]], cx);
    cx.simulate_keystrokes("shift-end");

    view.update_in(cx, |view, window, cx| {
        window.blur(cx);
        view.open_find_on_selection(window, cx);
    });
    assert_eq!(
        view.read_with(cx, |view, _| view.find.text.clone()),
        "alpha"
    );

    view.update_in(cx, |view, window, cx| {
        window.blur(cx);
        view.close_find(window, cx);
    });
    assert!(cx.update(|window, cx| view.read(cx).focus_handle.is_focused(window)));
}

#[gpui::test]
fn copy_with_nothing_selected_leaves_the_clipboard_alone(cx: &mut gpui::TestAppContext) {
    let (_view, cx) = finding_tab(&[&["alpha"]], cx);
    cx.write_to_clipboard(gpui::ClipboardItem::new_string("kept".to_owned()));

    cx.simulate_keystrokes("cmd-c");

    assert_eq!(clipboard_text(cx).as_deref(), Some("kept"));
}

#[gpui::test]
fn a_selection_stays_on_its_lines_when_its_file_is_read_again_with_a_line_above(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = finding_tab(&[&["alpha", "beta"]], cx);
    let on_beta = in_gutter(&view, 0, 1, cx);
    cx.simulate_event(gpui::MouseDownEvent {
        button: gpui::MouseButton::Left,
        position: on_beta,
        modifiers: gpui::Modifiers::none(),
        click_count: 3,
        first_mouse: false,
    });
    cx.simulate_mouse_up(on_beta, gpui::MouseButton::Left, gpui::Modifiers::none());

    view.update(cx, |view, cx| {
        view.land_file(&path(0), added_rows(&["new", "alpha", "beta"]), false, cx);
    });
    cx.simulate_keystrokes("cmd-c");

    assert_eq!(clipboard_text(cx).as_deref(), Some("beta"));
}

#[gpui::test]
fn a_hidden_tab_lets_its_selection_go_with_its_rows(cx: &mut gpui::TestAppContext) {
    let (view, cx) = finding_tab(&[&["alpha"]], cx);
    view.update(cx, |view, cx| view.set_in_front(true, cx));
    cx.simulate_keystrokes("cmd-a");
    assert!(view.read_with(cx, |view, _| view.selection.is_some()));

    view.update(cx, |view, cx| view.set_in_front(false, cx));

    assert!(view.read_with(cx, |view, _| view.selection.is_none()));
}

pub(super) fn land(
    paths: &[String],
    view: &gpui::Entity<AllChangesTab>,
    cx: &mut gpui::VisualTestContext,
) {
    land_by(paths, multishell_git::ChangesSince::Head, view, cx);
}

pub(super) fn listing_order(since: multishell_git::ChangesSince) -> FileListingOrder {
    FileListingOrder {
        since,
        counting: multishell_git::StatusCounting::default(),
        lists_ignored: false,
    }
}

pub(super) fn reading_order() -> FileReadOrder {
    FileReadOrder {
        since: multishell_git::ChangesSince::Head,
        algorithm: Default::default(),
    }
}

pub(super) fn since_branch(name: &str) -> multishell_git::ChangesSince {
    multishell_git::ChangesSince::BranchedFrom(name.to_owned())
}

pub(super) fn land_by(
    paths: &[String],
    since: multishell_git::ChangesSince,
    view: &gpui::Entity<AllChangesTab>,
    cx: &mut gpui::VisualTestContext,
) {
    let order = listing_order(since);
    view.update(cx, |view, cx| {
        view.land_list(listed(paths), order, reading_order(), cx);
    });
    cx.run_until_parked();
}

pub(super) fn listed(paths: &[String]) -> Vec<ListedChange> {
    paths
        .iter()
        .map(|path| ListedChange {
            path: path.clone(),
            kind: ChangeKind::Modified,
            lines: Some(LineCounts::new(1, 1)),
        })
        .collect()
}

#[gpui::test]
fn a_collapsed_file_on_screen_is_not_near_enough_to_read(cx: &mut gpui::TestAppContext) {
    cx.update(set_default_appearance_for_test);
    let (view, cx) = cx.add_window_view(|_, cx| AllChangesTab::new(WorktreeId::new("/repo"), cx));
    view.update(cx, |view, cx| {
        view.files = unread_files(3);
        view.toggle_collapsed(1, cx);
    });
    cx.run_until_parked();

    let near = view.read_with(cx, |view, _| view.near.clone());
    assert!(near.contains(&path(0)));
    assert!(!near.contains(&path(1)));
    assert!(near.contains(&path(2)));
}

/// Lines 1 to `count` replaced: Unified draws each twice over, Split once.
pub(super) fn replaced_lines(count: u32) -> Content {
    let removed = (1..=count).map(|line| format!("-old {line}"));
    let added = (1..=count).map(|line| format!("+new {line}"));
    patched(&removed.chain(added).collect::<Vec<_>>())
}

#[gpui::test]
fn a_file_read_counts_its_own_rows_until_a_later_change_outdates_them(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = tab_of(vec![added_rows(&["a", "b", "c"])], cx);
    assert_eq!(
        view.read_with(cx, |view, _| view.counts()),
        LineCounts::new(3, 0)
    );

    view.update(cx, |view, cx| {
        view.files[0].change.lines = None;
        view.read_with = Some(reading_order());
        view.rebuild(cx);
    });
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |view, _| view.counts()),
        LineCounts::new(3, 0)
    );
    assert!(cx.debug_bounds("all-changes-counts 0").is_some());

    land(&[path(0)], &view, cx);
    assert_eq!(
        view.read_with(cx, |view, _| view.counts()),
        LineCounts::new(1, 1)
    );
}

#[gpui::test]
fn a_tab_is_found_by_a_tab_and_not_by_the_spaces_it_is_drawn_as(cx: &mut gpui::TestAppContext) {
    let (view, cx) = finding_tab(&[&["\tlet\tx", "    let"]], cx);
    let found = |text: &str, cx: &mut gpui::VisualTestContext| {
        view.update_in(cx, |view, window, cx| view.show_find_text(text, window, cx));
        let drawn = view.read_with(cx, |view, _| view.drawn_matches(0));
        let (matches, _) = drawn.unwrap();
        let places = matches.iter().map(|it| (it.at, it.range.clone()));
        places.collect::<Vec<_>>()
    };

    assert_eq!(found("\tlet", cx), [(0, 0..7)]);
    assert_eq!(found("    let", cx), [(1, 0..7)]);
}

pub(super) fn unread_tab(
    count: usize,
    cx: &mut gpui::TestAppContext,
) -> (gpui::Entity<AllChangesTab>, &mut gpui::VisualTestContext) {
    tab_not_yet_listed(unread_files(count), "/repo", cx)
}

fn lit_file(
    view: &gpui::Entity<AllChangesTab>,
    cx: &mut gpui::VisualTestContext,
) -> Option<String> {
    view.read_with(cx, |view, _| view.lit_file().map(str::to_owned))
}

#[gpui::test]
fn the_lit_file_is_the_one_at_the_top_and_its_move_is_told(cx: &mut gpui::TestAppContext) {
    let (view, cx) = unread_tab(30, cx);
    let moves = std::rc::Rc::new(std::cell::Cell::new(0));
    let counting = moves.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, _: &LitFileMoved, _| {
            counting.set(counting.get() + 1)
        })
        .detach();
    });
    assert_eq!(lit_file(&view, cx), Some(path(0)));

    let fifth = view.read_with(cx, |view, _| view.header_of(&path(5)).unwrap_or_default());
    held_after_scrolling_to(fifth, &view, cx);
    assert_eq!(lit_file(&view, cx), Some(path(5)));

    held_after_scrolling_to(fifth - 1, &view, cx);
    assert_eq!(lit_file(&view, cx), Some(path(4)));
    assert_eq!(moves.get(), 2);
}

#[gpui::test]
fn a_revealed_file_too_near_the_end_to_reach_the_top_stays_lit_until_a_scroll(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = unread_tab(30, cx);

    view.update(cx, |view, cx| view.reveal(&path(29), cx));
    cx.run_until_parked();
    assert_ne!(file_at_top(&view, cx), Some(path(29)));
    assert_eq!(lit_file(&view, cx), Some(path(29)));

    swipe_rows(&[(0.0, 60.0)], cx);

    let at_top = file_at_top(&view, cx);
    assert_ne!(at_top, Some(path(29)));
    assert_eq!(lit_file(&view, cx), at_top);
}

pub(super) fn file_at_top(
    view: &gpui::Entity<AllChangesTab>,
    cx: &mut gpui::VisualTestContext,
) -> Option<String> {
    view.read_with(cx, |view, _| {
        let top = view.items.get(view.list.logical_scroll_top().item_ix)?;
        Some(view.files.get(top.file())?.change.path.clone())
    })
}

pub(super) fn item_at_top(
    view: &gpui::Entity<AllChangesTab>,
    cx: &mut gpui::VisualTestContext,
) -> Option<Item> {
    view.read_with(cx, |view, _| {
        view.items
            .get(view.list.logical_scroll_top().item_ix)
            .cloned()
    })
}

pub(super) fn switch_layout(
    is_split_chosen: bool,
    view: &gpui::Entity<AllChangesTab>,
    cx: &mut gpui::VisualTestContext,
) {
    view.update(cx, |view, cx| view.switch_layout(is_split_chosen, cx));
    cx.run_until_parked();
}

#[gpui::test]
fn a_switch_keeps_the_line_at_the_top_and_back_from_split_takes_the_left_sides(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = tab_of(
        vec![replaced_lines(40), replaced_lines(40), replaced_lines(40)],
        cx,
    );
    let new_eleven = Item::Row { file: 0, row: 50 };
    let item = view.read_with(cx, |view, _| {
        view.items.iter().position(|item| *item == new_eleven)
    });
    held_after_scrolling_to(item.unwrap_or_default(), &view, cx);

    switch_layout(true, &view, cx);
    assert_eq!(item_at_top(&view, cx), Some(Item::Row { file: 0, row: 10 }));

    switch_layout(false, &view, cx);
    let old_eleven = Item::Row { file: 0, row: 10 };
    assert_eq!(item_at_top(&view, cx), Some(old_eleven));
}

#[gpui::test]
fn split_draws_one_column_only_for_a_file_all_added_or_all_removed(cx: &mut gpui::TestAppContext) {
    use super::super::diff::rows_column::RowsColumn;
    let contents = [
        vec![" kept", "+new"],
        vec![" kept", "-old"],
        vec!["+new", "+newer"],
        vec!["-old", "-older"],
        vec!["-old", "+new"],
        vec![" kept"],
    ];
    let count = contents.len();
    let (view, cx) = tab_of(contents.iter().map(|lines| patched(lines)).collect(), cx);

    switch_layout(true, &view, cx);

    let searched: Vec<_> = view.read_with(cx, |view, _| {
        (0..count).map(|file| view.searched_column(file)).collect()
    });
    let [split, whole] = [RowsColumn::OnDisk, RowsColumn::Unified].map(Some);
    assert_eq!(searched, [split, split, whole, whole, split, whole]);
}

#[gpui::test]
fn a_selection_keeps_its_line_across_a_switch_to_split(cx: &mut gpui::TestAppContext) {
    use super::super::diff::rows_column::RowsColumn;
    use super::super::diff::text_selection::{TextPoint, TextSelection};
    let (view, cx) = tab_of(vec![replaced_lines(4)], cx);
    let at = |row, offset| TextPoint { row, offset };
    view.update(cx, |view, _| {
        view.selection = Some(FileSelection {
            path: path(0),
            selection: TextSelection::of(RowsColumn::Unified, at(5, 0)..at(5, 3)),
        });
    });

    switch_layout(true, &view, cx);

    let drawn = view.read_with(cx, |view, _| {
        view.shown_selection()
            .map(|(file, selection)| (file, selection.clone()))
    });
    assert_eq!(
        drawn,
        Some((0, TextSelection::of(RowsColumn::OnDisk, at(1, 0)..at(1, 3))))
    );
}

#[gpui::test]
fn finds_chosen_match_stays_on_its_line_across_a_switch_to_split(cx: &mut gpui::TestAppContext) {
    let (view, cx) = tab_of(vec![replaced_lines(30)], cx);
    cx.simulate_keystrokes("cmd-f");
    cx.simulate_input("new 2");
    cx.simulate_keystrokes("cmd-g cmd-g cmd-g cmd-g cmd-g cmd-g");
    cx.run_until_parked();
    assert_eq!(selected_place(&view, cx), Some((path(0), 54)));

    switch_layout(true, &view, cx);

    assert_eq!(selected_place(&view, cx), Some((path(0), 24)));
}

fn press_bar_menu_button(cx: &mut gpui::VisualTestContext) {
    let width = cx.update(|window, _| window.viewport_size().width);
    let button = gpui::point(
        width - px(menu_right_inset(0) - MENU_BUTTON_SIDE / 2.0),
        px(BAR_HEIGHT / 2.0),
    );
    cx.simulate_click(button, gpui::Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
fn collapse_all_then_expand_all_from_the_bar_menu(cx: &mut gpui::TestAppContext) {
    let (view, cx) = unread_tab(3, cx);
    view.update(cx, |view, cx| view.toggle_collapsed(1, cx));

    press_bar_menu_button(cx);
    click("context-menu-item 0", cx);
    let collapsed = view.read_with(cx, |view, _| {
        (0..3)
            .filter(|file| view.is_collapsed(&path(*file)))
            .count()
    });
    assert_eq!(collapsed, 3);
    assert!(view.read_with(cx, |view, _| view.expands_all()));

    press_bar_menu_button(cx);
    click("context-menu-item 0", cx);
    let collapsed = view.read_with(cx, |view, _| {
        (0..3)
            .filter(|file| view.is_collapsed(&path(*file)))
            .count()
    });
    assert_eq!(collapsed, 0);
}

#[gpui::test]
fn a_second_press_on_the_bars_menu_button_closes_its_menu(cx: &mut gpui::TestAppContext) {
    let (view, cx) = unread_tab(3, cx);
    let is_open =
        |cx: &mut gpui::VisualTestContext| view.read_with(cx, |view, _| view.bar_menu.is_some());

    press_bar_menu_button(cx);
    assert!(is_open(cx));

    press_bar_menu_button(cx);
    assert!(!is_open(cx));
}
